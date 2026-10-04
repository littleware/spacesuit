"""Measure the frozen WP-022 limits in a disposable native Linux container.

The caller must verify the runner architecture before starting the container;
QEMU execution is not native resource qualification. No task content is used.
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
    return json.dumps(value, separators=(",", ":")).encode()


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()


def process_status(pid):
    return dict(line.split(":", 1) for line in
                Path(f"/proc/{pid}/status").read_text().splitlines())


def cpu_ticks(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().split()
    return int(fields[13]) + int(fields[14])


def timeout(_signal, _frame):
    raise TimeoutError("worker response exceeded two seconds")


def participant(project, member):
    return {
        "id": digest(project + str(member)), "project": project,
        "environment": f"env-{project}-{member}",
        "thread": f"thread-{project}-{member}", "description": "x" * 256,
        "ready": True,
    }


def bounded_state():
    projects = {}
    for number in range(64):
        project = f"project-{number:02d}"
        rooms = [{
            "id": digest(project + ":room:" + str(room)), "kind": "group",
            "scope": "sustained",
            "members": [participant(project, member) for member in range(8)],
            "generation": 1, "created_at": 1000, "touched_at": 1000,
            "expires_at": 1800, "mirror": "confirmed", "closed": False,
        } for room in range(8)]
        projects[project] = {
            "configuration_generation": 1, "rooms": rooms, "messages": [],
            "requests": [], "receipts": [], "traffic": [], "next_position": 0,
        }
    state = {"version": 2, "revision": 1, "projects": projects, "guards": []}
    while len(encode(state)) > 1024 * 1024 - 4096:
        next(value for value in reversed(list(projects.values()))
             if value["rooms"])["rooms"].pop()
    return state


def measure(root, architecture):
    worker = subprocess.Popen(
        [str(root / "spacesuit-collaboration-worker")],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
    )
    try:
        time.sleep(.1)
        before = process_status(worker.pid)
        ticks = cpu_ticks(worker.pid)
        time.sleep(1)
        after = process_status(worker.pid)
        idle = {
            "rssKiB": int(after["VmRSS"].split()[0]),
            "cpuTicksPerSecond": cpu_ticks(worker.pid) - ticks,
            "contextSwitchesPerSecond": sum(int(after[key]) - int(before[key])
                for key in ("voluntary_ctxt_switches", "nonvoluntary_ctxt_switches")),
            "threads": int(after["Threads"]),
            "fileDescriptors": len(list(Path(f"/proc/{worker.pid}/fd").iterdir())),
        }
        assert idle["cpuTicksPerSecond"] == 0
        assert idle["threads"] == 1 and idle["fileDescriptors"] == 3
        assert not select.select([worker.stdout], [], [], 0)[0]
        state = bounded_state()
        response_ms = []
        configuration = dict(enabled=True, allow_direct=True, allow_group=True,
            allow_membership_changes=True, allow_close=True,
            allow_owner_messages=True, instructions="")
        for sequence in range(1, 21):
            request = {
                "correlation": {
                    "version": 2, "release": digest("fixture"),
                    "worker_generation": 1, "request_sequence": sequence,
                    "configuration_generation": 1, "state_revision": state["revision"],
                },
                "state": state,
                "facts": {"project": "project-00", "configuration": configuration,
                    "configuration_generation": 1,
                    "participants": [participant("project-00", m) for m in range(8)],
                    "mirror_ready": True, "now": 1000},
                "event": {"kind": "drive"},
            }
            data = encode(request)
            started = time.monotonic()
            signal.setitimer(signal.ITIMER_REAL, 2)
            try:
                worker.stdin.write(struct.pack("!I", len(data)) + data)
                worker.stdin.flush()
                size = struct.unpack("!I", worker.stdout.read(4))[0]
                assert 0 < size <= 2 * 1024 * 1024
                proposal = json.loads(worker.stdout.read(size))
            finally:
                signal.setitimer(signal.ITIMER_REAL, 0)
            response_ms.append((time.monotonic() - started) * 1000)
            assert proposal["failure"] is None
            assert proposal["correlation"] == request["correlation"]
            state = proposal["state"]
        peak = int(process_status(worker.pid)["VmHWM"].split()[0])
        assert peak <= 32 * 1024 and max(response_ms) <= 2000
        request = {
            "version": 1, "request_id": "measure", "expires_at": 1500,
            "configuration_generation": 1,
            "operation": {"kind": "send", "room": digest("room"),
                "generation": 1, "text": "x" * 4096},
        }
        encoded = base64.urlsafe_b64encode(encode(request)).decode().rstrip("=")
        helper = str(root / "spacesuit-collaborate")
        helper_peak, helper_ms = 0, []
        for _ in range(20):
            # Hold the helper at its real maximum-size output write. VmHWM is
            # reset by exec, unlike wait4's inherited Python high-water value.
            command = subprocess.Popen([helper, "request", encoded],
                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                stderr=subprocess.PIPE, pipesize=4096)
            try:
                time.sleep(.05)
                assert command.poll() is None
                sample = process_status(command.pid)
                helper_peak = max(helper_peak, int(sample["VmHWM"].split()[0]))
                output, error = command.communicate(timeout=2)
                assert command.returncode == 0 and not error and len(output) > 4096
            finally:
                if command.poll() is None:
                    command.kill()
                    command.wait()
            started = time.monotonic()
            result = subprocess.run([helper, "request", encoded],
                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE, timeout=2, check=True)
            assert not result.stderr
            helper_ms.append((time.monotonic() - started) * 1000)
        assert helper_peak <= 8 * 1024
        worker.stdin.close()
        started = time.monotonic()
        assert worker.wait(timeout=1) == 0
        return {
            "architecture": architecture, "execution": "native-linux", "idle": idle,
            "boundedStateBytes": len(encode(state)), "workerPeakRssKiB": peak,
            "workerMaxResponseMs": round(max(response_ms), 3),
            "helperPeakRssKiB": helper_peak,
            "helperMaxRequestMs": round(max(helper_ms), 3),
            "workerShutdownMs": round((time.monotonic() - started) * 1000, 3),
        }
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        if worker.poll() is None:
            worker.kill()
            worker.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--version", required=True)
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
            entry = next(f for f in bundle["files"]
                         if f["architecture"] == architecture and f["name"] == name)
            (root / name).write_bytes(base64.b64decode(entry["data"]))
            (root / name).chmod(0o500)
        print(json.dumps(measure(root, architecture)), flush=True)


if __name__ == "__main__":
    main()
