"""Measure current WP-022 IPC/helper limits in a disposable Linux container.

The empty credential fixture performs no provider request. Provider/TLS peaks
must also be sampled during installed acceptance. The caller attests native
architecture; use --emulated for functional checks under QEMU.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import platform
import select
import signal
import struct
import subprocess
import tempfile
import time

from build_bundle import BUNDLE_LIMIT, unique_object, verify_bundle


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":")).encode()


def token(value):
    return base64.urlsafe_b64encode(encode(value)).decode().rstrip("=")


def digest(value):
    return hashlib.sha256(value).hexdigest()


def stable_hash(parts):
    return base64.urlsafe_b64encode(hashlib.sha256(encode(parts)).digest()).decode().rstrip("=")


def process_status(pid):
    return dict(line.split(":", 1) for line in
                Path(f"/proc/{pid}/status").read_text().splitlines())


def cpu_ticks(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().split()
    return int(fields[13]) + int(fields[14])


def timeout(_signal, _frame):
    raise TimeoutError("bounded collaboration operation exceeded its deadline")


def fixture():
    binding = dict(project_id="project", provider_kind="slack",
        provider_installation_id="installation", tenant_id="T123", space_id="C123",
        application_id="A123", credential_ref="unavailable-fixture",
        configuration_generation=1, lobby_id="100.000001", owner_id="UOWNER")
    def agent(thread):
        return "agent:v1:" + stable_hash(["slack", "T123", "C123"]) + ":" + stable_hash([
            "installation", "project", thread])
    request = dict(version=3, operation=dict(op="post", to=[agent(str(i)) for i in range(8)], text="x" * 4096))
    call = dict(kind="call", version=3, call_id="a" * 32, release="b" * 64,
        worker_generation=1, binding=binding, caller=agent("source"),
        caller_locator=dict(environment_id="environment", thread_id="source"), request=request)
    def reference(kind, object_id, parent=None):
        value = dict(version=1, provider_kind="slack", tenant_id="T123", space_id="C123",
                     kind=kind, object_id=object_id)
        if parent is not None:
            value["root_id"] = parent
        return "provider:v1:" + token(value)
    def message(index):
        return dict(message=reference("message", f"200.{index:06d}", "200.000000"),
                    author=dict(kind="agent", agent=agent("source")), text="x" * 4096,
                    content_state="complete", metadata=None)
    result = dict(kind="messages", conversation=reference("conversation", "200.000000"),
                  root=message(0), messages=[message(i) for i in range(1, 9)], next_cursor=None)
    return call, result


def attachment(inbox, call_id, result):
    owned_id = f"collaboration-{call_id}-{'result' if result else 'challenge'}"
    attachment_id = "attachment-" + digest(owned_id.encode())
    return inbox / ("attachment-" + digest(attachment_id.encode()))


def immutable(path, value):
    with path.open("xb") as stream:
        stream.write(encode(value))
    path.chmod(0o400)


def measure_helper(helper, request, outcome, inbox):
    peak, request_ms, result_ms, result_bytes = 0, [], [], 0
    for _ in range(20):
        started = time.monotonic()
        command = subprocess.Popen([helper, "request", token(request)],
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        paths = []
        try:
            assert select.select([command.stdout], [], [], 2)[0]
            ready = command.stdout.readline().decode().strip().split(" ")
            assert len(ready) == 3 and ready[0] == "SPACESUIT_COLLABORATION_READY_V3"
            call_id, request_digest = ready[1:]
            assert request_digest == digest(encode(request))
            peak = max(peak, int(process_status(command.pid)["VmHWM"].split()[0]))
            expires = int(time.time()) + 120
            challenge = dict(kind="challenge", version=3, call_id=call_id,
                request_digest=request_digest, challenge="c" * 32, expires_at=expires)
            path = attachment(inbox, call_id, False)
            immutable(path, challenge)
            paths.append(path)
            output, error = command.communicate(timeout=10)
            assert command.returncode == 0 and not error
            lines = output.decode().splitlines()
            assert f"SPACESUIT_COLLABORATION_CONFIRM_V3 {call_id} {'c' * 32} {request_digest}" in lines
            assert json.loads(lines[-1]) == dict(kind="pending", version=3, call_id=call_id, expires_at=expires)
            request_ms.append((time.monotonic() - started) * 1000)
            result = dict(kind="tool_result", version=3, call_id=call_id, expires_at=expires, result=outcome)
            result_bytes = len(encode(result))
            assert 4096 < result_bytes <= 64 * 1024
            path = attachment(inbox, call_id, True)
            immutable(path, result)
            paths.append(path)
            started = time.monotonic()
            command = subprocess.Popen([helper, "result", call_id],
                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, pipesize=4096)
            # The full 8-item page holds this real helper at its stdout write.
            assert select.select([command.stdout], [], [], 2)[0]
            peak = max(peak, int(process_status(command.pid)["VmHWM"].split()[0]))
            output, error = command.communicate(timeout=30)
            assert command.returncode == 0 and not error and json.loads(output) == result
            result_ms.append((time.monotonic() - started) * 1000)
        finally:
            if command.poll() is None:
                command.kill()
                command.wait()
            for path in paths:
                path.unlink()
    assert peak <= 8 * 1024 and max(request_ms) <= 10_000 and max(result_ms) <= 30_000
    return dict(helperPeakRssKiB=peak, helperMaxRequestMs=round(max(request_ms), 3),
                helperMaxResultMs=round(max(result_ms), 3), helperResultBytes=result_bytes)


def measure(root, architecture, emulated):
    secrets = root / "secrets"
    secrets.mkdir(mode=0o700)
    inbox = Path("/run/spacesuit/radio/inbox")
    # Never run against an installed task's inbox.
    inbox.mkdir(mode=0o700, parents=True, exist_ok=False)
    worker = subprocess.Popen([str(root / "spacesuit-collaboration-worker"), "--secrets-root", str(secrets)],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    try:
        time.sleep(.1)
        before = process_status(worker.pid)
        ticks = cpu_ticks(worker.pid)
        time.sleep(1)
        after = process_status(worker.pid)
        idle = dict(rssKiB=int(after["VmRSS"].split()[0]),
            cpuTicksPerSecond=cpu_ticks(worker.pid) - ticks,
            contextSwitchesPerSecond=sum(int(after[key]) - int(before[key])
                for key in ("voluntary_ctxt_switches", "nonvoluntary_ctxt_switches")),
            threads=int(after["Threads"]),
            fileDescriptors=len(list(Path(f"/proc/{worker.pid}/fd").iterdir())))
        assert idle["cpuTicksPerSecond"] == 0
        assert idle["threads"] == 1 and idle["fileDescriptors"] == 3
        assert not select.select([worker.stdout], [], [], 0)[0]
        call, outcome = fixture()
        response_ms = []
        for sequence in range(20):
            call["call_id"] = f"{sequence:032x}"
            data = encode(call)
            started = time.monotonic()
            signal.setitimer(signal.ITIMER_REAL, 30)
            try:
                worker.stdin.write(struct.pack("!I", len(data)) + data)
                worker.stdin.flush()
                size = struct.unpack("!I", worker.stdout.read(4))[0]
                assert 0 < size <= 128 * 1024
                response = json.loads(worker.stdout.read(size))
            finally:
                signal.setitimer(signal.ITIMER_REAL, 0)
            response_ms.append((time.monotonic() - started) * 1000)
            assert response["call_id"] == call["call_id"] and response["release"] == call["release"]
            assert response["result"] == dict(kind="error", code="unauthorized", submission="not_submitted", retry_after_ms=None)
        peak = int(process_status(worker.pid)["VmHWM"].split()[0])
        assert peak <= 32 * 1024 and max(response_ms) <= 30_000
        helper = measure_helper(str(root / "spacesuit-collaborate"), call["request"], outcome, inbox)
        worker.stdin.close()
        started = time.monotonic()
        assert worker.wait(timeout=1) == 0
        return dict(architecture=architecture, execution="emulated-linux" if emulated else "native-linux",
            scope="bounded worker IPC with unavailable credentials and full helper request/result",
            idle=idle, workerRequestBytes=len(encode(call)), workerPeakRssKiB=peak,
            workerMaxResponseMs=round(max(response_ms), 3), **helper,
            workerShutdownMs=round((time.monotonic() - started) * 1000, 3))
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        if worker.poll() is None:
            worker.kill()
            worker.wait()
        inbox.rmdir()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--emulated", action="store_true")
    args = parser.parse_args()
    architecture = {"x86_64": "x86-64", "aarch64": "aarch64"}[platform.machine()]
    with args.bundle.open("rb") as stream:
        data = stream.read(BUNDLE_LIMIT + 1)
    assert len(data) <= BUNDLE_LIMIT
    bundle = json.loads(data, object_pairs_hook=unique_object)
    verify_bundle(bundle, args.version)
    signal.signal(signal.SIGALRM, timeout)
    with tempfile.TemporaryDirectory(dir="/var/lib/spacesuit/state") as directory:
        root = Path(directory)
        for name in ("spacesuit-collaboration-worker", "spacesuit-collaborate"):
            entry = next(f for f in bundle["files"] if f["architecture"] == architecture and f["name"] == name)
            (root / name).write_bytes(base64.b64decode(entry["data"]))
            (root / name).chmod(0o500)
        print(json.dumps(measure(root, architecture, args.emulated)), flush=True)


if __name__ == "__main__":
    main()
