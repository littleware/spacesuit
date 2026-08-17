from __future__ import annotations

# specification tooling linkage: TC-ACC-CODEX-001, TC-SEC-PLATFORM-002.

import base64
import hashlib
import json
import os
from pathlib import Path
import queue
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from typing import Callable
import unittest
from urllib.parse import urlparse


ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "Cargo.toml"
FAKE_SERVER = Path(__file__).with_name("fake_app_server.py")
FAKE_CONNECTOR = Path(__file__).with_name("fake_connector.py")
TARGET = ROOT / "target"
TOKEN_ENV = "SPACESUIT_WP001_TEST_TOKEN"
TOKEN = "wp001-secret-token-value"
DIGEST_A = "sha256:" + "a" * 64
DIGEST_B = "sha256:" + "b" * 64
DIGEST_C = "sha256:" + "c" * 64
DIGEST_D = "sha256:2f93b991a488a6fd240d6543e51ffb88b80ebb64b751d2e3c5bf1520167e8e7d"
WEBSOCKET_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def cargo_environment() -> dict[str, str]:
    environment = dict(os.environ)
    environment["CARGO_TARGET_DIR"] = str(TARGET)
    environment.pop("CARGO_BUILD_TARGET", None)
    return environment


def binary_path() -> Path:
    suffix = ".exe" if os.name == "nt" else ""
    return TARGET / "debug" / f"wp001-codex-probe{suffix}"


def listen(family: socket.AddressFamily) -> socket.socket:
    server = socket.socket(family, socket.SOCK_STREAM)
    if family == socket.AF_INET6:
        server.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
        server.bind(("::1", 0))
    else:
        server.bind(("127.0.0.1", 0))
    server.listen(1)
    server.settimeout(5)
    return server


def host_port(server: socket.socket) -> tuple[str, int]:
    address = server.getsockname()
    return str(address[0]), int(address[1])


def websocket_url(host: str, port: int) -> str:
    return f"ws://[{host}]:{port}" if ":" in host else f"ws://{host}:{port}"


def recv_until(connection: socket.socket, delimiter: bytes, maximum: int) -> bytes:
    value = bytearray()
    while delimiter not in value:
        chunk = connection.recv(4096)
        if not chunk:
            raise AssertionError("connection closed before delimiter")
        value.extend(chunk)
        if len(value) > maximum:
            raise AssertionError("bounded fixture input exceeded")
    return bytes(value)


def recv_exact(connection: socket.socket, length: int) -> bytes:
    value = bytearray()
    while len(value) < length:
        chunk = connection.recv(length - len(value))
        if not chunk:
            raise AssertionError("connection closed before frame completed")
        value.extend(chunk)
    return bytes(value)


def read_http_request(connection: socket.socket) -> tuple[str, dict[str, str]]:
    raw = recv_until(connection, b"\r\n\r\n", 64 * 1024)
    head = raw.split(b"\r\n\r\n", 1)[0].decode("ascii")
    lines = head.split("\r\n")
    headers: dict[str, str] = {}
    for line in lines[1:]:
        name, value = line.split(":", 1)
        headers[name.strip().lower()] = value.strip()
    return lines[0], headers


def websocket_server_handshake(connection: socket.socket, token: str) -> None:
    request_line, headers = read_http_request(connection)
    if not request_line.startswith("GET "):
        raise AssertionError("fixture expected a WebSocket GET")
    if headers.get("authorization") != f"Bearer {token}":
        raise AssertionError("fixture received the wrong bearer token")
    key = headers.get("sec-websocket-key")
    if key is None:
        raise AssertionError("fixture did not receive a WebSocket key")
    accept = base64.b64encode(hashlib.sha1((key + WEBSOCKET_GUID).encode("ascii")).digest())
    connection.sendall(
        b"HTTP/1.1 101 Switching Protocols\r\n"
        b"Upgrade: websocket\r\n"
        b"Connection: Upgrade\r\n"
        b"Sec-WebSocket-Accept: " + accept + b"\r\n\r\n"
    )


def websocket_read_frame(connection: socket.socket) -> tuple[int, bytes]:
    first, second = recv_exact(connection, 2)
    opcode = first & 0x0F
    masked = bool(second & 0x80)
    length = second & 0x7F
    if length == 126:
        length = struct.unpack("!H", recv_exact(connection, 2))[0]
    elif length == 127:
        length = struct.unpack("!Q", recv_exact(connection, 8))[0]
    if length > 8 * 1024 * 1024:
        raise AssertionError("fixture received an oversized frame")
    mask = recv_exact(connection, 4) if masked else b""
    payload = recv_exact(connection, length)
    if masked:
        payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
    return opcode, payload


def websocket_send_frame(connection: socket.socket, opcode: int, payload: bytes) -> None:
    header = bytearray([0x80 | opcode])
    if len(payload) < 126:
        header.append(len(payload))
    elif len(payload) <= 0xFFFF:
        header.append(126)
        header.extend(struct.pack("!H", len(payload)))
    else:
        header.append(127)
        header.extend(struct.pack("!Q", len(payload)))
    connection.sendall(bytes(header) + payload)


def websocket_send_client_frame(connection: socket.socket, opcode: int, payload: bytes) -> None:
    mask = b"\x01\x02\x03\x04"
    header = bytearray([0x80 | opcode])
    if len(payload) < 126:
        header.append(0x80 | len(payload))
    elif len(payload) <= 0xFFFF:
        header.append(0x80 | 126)
        header.extend(struct.pack("!H", len(payload)))
    else:
        header.append(0x80 | 127)
        header.extend(struct.pack("!Q", len(payload)))
    masked = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
    connection.sendall(bytes(header) + mask + masked)


def run_fake_official_client(
    endpoint: str,
    token: str | None = TOKEN,
    expected_status: int = 101,
) -> None:
    parsed = urlparse(endpoint)
    if parsed.hostname is None or parsed.port is None:
        raise AssertionError("typed tunnel receipt has no host or port")
    key = base64.b64encode(b"wp001-client-key").decode("ascii")
    host_header = f"[{parsed.hostname}]:{parsed.port}" if ":" in parsed.hostname else f"{parsed.hostname}:{parsed.port}"
    with socket.create_connection((parsed.hostname, parsed.port), timeout=5) as connection:
        connection.settimeout(5)
        authorization = "" if token is None else f"Authorization: Bearer {token}\r\n"
        connection.sendall(
            (
                "GET / HTTP/1.1\r\n"
                f"Host: {host_header}\r\n"
                "Upgrade: websocket\r\n"
                "Connection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {key}\r\n"
                "Sec-WebSocket-Version: 13\r\n"
                f"{authorization}\r\n"
            ).encode("ascii")
        )
        status, headers = read_http_request(connection)
        if not status.startswith(f"HTTP/1.1 {expected_status} "):
            raise AssertionError(f"fake official client received unexpected status: {status}")
        if expected_status != 101:
            return
        expected = base64.b64encode(hashlib.sha1((key + WEBSOCKET_GUID).encode("ascii")).digest()).decode("ascii")
        if headers.get("sec-websocket-accept") != expected:
            raise AssertionError("fake official client received the wrong WebSocket accept value")
        websocket_send_client_frame(
            connection,
            1,
            json.dumps(
                {
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "clientInfo": {"name": "fake-official-client", "version": "0.1.0"},
                        "capabilities": {"experimentalApi": False},
                    },
                },
                separators=(",", ":"),
            ).encode("utf-8"),
        )
        opcode, payload = websocket_read_frame(connection)
        if opcode != 1 or json.loads(payload).get("id") != 1:
            raise AssertionError("fake official client did not receive initialize result")
        websocket_send_client_frame(connection, 1, b'{"method":"initialized"}')
        websocket_send_client_frame(connection, 8, b"")
        opcode, _ = websocket_read_frame(connection)
        if opcode != 8:
            raise AssertionError("fake official client did not receive a close response")


def initialize_response() -> dict[str, object]:
    return {
        "id": 1,
        "result": {
            "codexHome": "/fixture/codex-home",
            "platformFamily": "unix",
            "platformOs": "linux",
            "userAgent": "spacesuit-wp001-probe/0.147.0 (fixture)",
        },
    }


class FixtureThread:
    def __init__(self, target: Callable[[], None]) -> None:
        self.error: BaseException | None = None

        def run() -> None:
            try:
                target()
            except BaseException as error:  # surfaced in the owning test thread
                self.error = error

        self.thread = threading.Thread(target=run, daemon=True)
        self.thread.start()

    def finish(self, test: unittest.TestCase, timeout: float = 6) -> None:
        self.thread.join(timeout)
        test.assertFalse(self.thread.is_alive(), "fixture server did not finish")
        if self.error is not None:
            raise self.error


def start_websocket_server(
    family: socket.AddressFamily = socket.AF_INET,
    response_value: dict[str, object] | None = None,
    complete_close: bool = True,
) -> tuple[str, str, int, FixtureThread]:
    server = listen(family)
    host, port = host_port(server)

    def serve() -> None:
        with server:
            connection, _ = server.accept()
            with connection:
                connection.settimeout(5)
                websocket_server_handshake(connection, TOKEN)
                opcode, payload = websocket_read_frame(connection)
                if opcode != 1 or json.loads(payload)["method"] != "initialize":
                    raise AssertionError("fixture expected the initialize request")
                websocket_send_frame(
                    connection,
                    1,
                    json.dumps(
                        response_value if response_value is not None else initialize_response(),
                        separators=(",", ":"),
                    ).encode("utf-8"),
                )
                if not complete_close:
                    return
                opcode, payload = websocket_read_frame(connection)
                initialized = json.loads(payload)
                if opcode != 1 or initialized.get("method") != "initialized":
                    raise AssertionError("fixture expected the initialized notification")
                opcode, payload = websocket_read_frame(connection)
                if opcode != 8:
                    raise AssertionError("fixture expected a close frame")
                websocket_send_frame(connection, 8, payload)

    return websocket_url(host, port), host, port, FixtureThread(serve)


def start_auth_websocket_server(
    accepted_token: str,
    reject_valid_token: bool = False,
) -> tuple[str, int, FixtureThread]:
    server = listen(socket.AF_INET)
    host, port = host_port(server)

    def serve() -> None:
        with server:
            connection, _ = server.accept()
            with connection:
                connection.settimeout(5)
                _, headers = read_http_request(connection)
                accepted = (
                    not reject_valid_token
                    and headers.get("authorization") == f"Bearer {accepted_token}"
                )
                if not accepted:
                    connection.sendall(
                        b"HTTP/1.1 401 Unauthorized\r\n"
                        b"Content-Length: 0\r\n"
                        b"Connection: close\r\n\r\n"
                    )
                    return
                key = headers.get("sec-websocket-key")
                if key is None:
                    raise AssertionError("fake official client omitted WebSocket key")
                accept = base64.b64encode(
                    hashlib.sha1((key + WEBSOCKET_GUID).encode("ascii")).digest()
                )
                connection.sendall(
                    b"HTTP/1.1 101 Switching Protocols\r\n"
                    b"Upgrade: websocket\r\n"
                    b"Connection: Upgrade\r\n"
                    b"Sec-WebSocket-Accept: " + accept + b"\r\n\r\n"
                )
                opcode, payload = websocket_read_frame(connection)
                if opcode != 1 or json.loads(payload).get("method") != "initialize":
                    raise AssertionError("fake official client did not initialize")
                websocket_send_frame(
                    connection,
                    1,
                    json.dumps(initialize_response(), separators=(",", ":")).encode("utf-8"),
                )
                opcode, payload = websocket_read_frame(connection)
                if opcode != 1 or json.loads(payload).get("method") != "initialized":
                    raise AssertionError("fake official client did not send initialized")
                opcode, payload = websocket_read_frame(connection)
                if opcode != 8:
                    raise AssertionError("fake official client did not close")
                websocket_send_frame(connection, 8, payload)

    return host, port, FixtureThread(serve)


def start_stalled_handshake_server() -> tuple[str, FixtureThread]:
    server = listen(socket.AF_INET)
    host, port = host_port(server)

    def serve() -> None:
        with server:
            connection, _ = server.accept()
            with connection:
                connection.settimeout(4)
                read_http_request(connection)
                while connection.recv(4096):
                    pass

    return websocket_url(host, port), FixtureThread(serve)


def start_echo_server(
    family: socket.AddressFamily,
) -> tuple[str, int, FixtureThread]:
    server = listen(family)
    host, port = host_port(server)

    def serve() -> None:
        with server:
            connection, _ = server.accept()
            with connection:
                connection.settimeout(5)
                while chunk := connection.recv(64 * 1024):
                    connection.sendall(chunk)

    return host, port, FixtureThread(serve)


def start_hold_server() -> tuple[str, int, FixtureThread]:
    server = listen(socket.AF_INET)
    host, port = host_port(server)

    def serve() -> None:
        with server:
            connection, _ = server.accept()
            with connection:
                connection.settimeout(10)
                try:
                    while connection.recv(64 * 1024):
                        pass
                except ConnectionError:
                    pass

    return host, port, FixtureThread(serve)


def process_exists(process_id: int) -> bool:
    try:
        os.kill(process_id, 0)
    except OSError:
        return False
    return True


class RustProbeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        subprocess.run(
            ["cargo", "test", "--manifest-path", str(MANIFEST), "--all-targets", "--locked"],
            cwd=ROOT,
            check=True,
            text=True,
            encoding="utf-8",
            errors="strict",
            env=cargo_environment(),
            timeout=180,
        )
        subprocess.run(
            ["cargo", "build", "--manifest-path", str(MANIFEST), "--locked"],
            cwd=ROOT,
            check=True,
            text=True,
            encoding="utf-8",
            errors="strict",
            env=cargo_environment(),
            timeout=180,
        )

    def identity_arguments(self) -> list[str]:
        return [
            "--probe-id",
            "probe-fixture-1",
            "--cell",
            "windows-11-amd64-docker-desktop",
            "--candidate-digest",
            DIGEST_A,
            "--collected-at",
            "2026-08-16T12:00:00Z",
            "--process-location",
            "fake-fixture",
            "--runtime-version",
            "0.147.0",
            "--runtime-asset-digest",
            DIGEST_B,
            "--runtime-binary-digest",
            DIGEST_C,
            "--generated-schema-digest",
            DIGEST_D,
        ]

    def stdio_command(
        self,
        output: Path,
        mode: str = "success",
        timeout_seconds: int = 5,
        server_arguments: list[str] | None = None,
    ) -> list[str]:
        return [
            str(binary_path()),
            "stdio",
            *self.identity_arguments(),
            "--output",
            str(output),
            "--timeout-seconds",
            str(timeout_seconds),
            "--",
            sys.executable,
            str(FAKE_SERVER),
            "--mode",
            mode,
            *(server_arguments or []),
        ]

    def run_probe(self, command: list[str], **kwargs: object) -> subprocess.CompletedProcess[str]:
        environment = kwargs.pop("env", None)
        return subprocess.run(
            command,
            cwd=ROOT,
            check=False,
            text=True,
            encoding="utf-8",
            errors="strict",
            capture_output=True,
            timeout=kwargs.pop("timeout", 10),
            env=environment,
            **kwargs,
        )

    def websocket_command(self, output: Path, url: str, timeout_seconds: int = 5) -> list[str]:
        return [
            str(binary_path()),
            "websocket",
            *self.identity_arguments(),
            "--output",
            str(output),
            "--url",
            url,
            "--token-env",
            TOKEN_ENV,
            "--timeout-seconds",
            str(timeout_seconds),
        ]

    def token_environment(self) -> dict[str, str]:
        environment = dict(os.environ)
        environment[TOKEN_ENV] = TOKEN
        return environment

    def test_stdio_probe_emits_bounded_exact_success_diagnostic(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "probe.json"
            process = self.run_probe(self.stdio_command(output))
            self.assertEqual(process.returncode, 0, process.stderr)
            stdout_record = json.loads(process.stdout)
            file_record = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(stdout_record, file_record)
            self.assertEqual(file_record["schema"], "spacesuit.wp001.diagnostic-probe/v1")
            self.assertEqual(file_record["status"], "passed")
            self.assertEqual(file_record["transport"], "stdio")
            handshake = file_record["handshake"]
            self.assertEqual(handshake["outcome"], "result")
            self.assertNotIn("initializeResponse", handshake)
            canonical = json.dumps(
                initialize_response()["result"],
                sort_keys=True,
                separators=(",", ":"),
            ).encode("utf-8")
            self.assertEqual(
                handshake["initializeResponseDigest"],
                "sha256:" + hashlib.sha256(canonical).hexdigest(),
            )
            self.assertEqual(handshake["notificationsBeforeInitialize"], 0)
            self.assertFalse(file_record["rawProtocolPersisted"])
            self.assertFalse(file_record["secretValuePersisted"])
            self.assertIsNotNone(file_record["executable"])
            self.assertGreater(file_record["executable"]["byteCount"], 0)
            self.assertNotIn("server/diagnostic", output.read_text(encoding="utf-8"))

    def test_stdio_probe_fails_closed_without_raw_protocol(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for mode, sentinel in (("non-json", "not-json"), ("error", "fixture rejection")):
                with self.subTest(mode=mode):
                    output = Path(temporary) / f"{mode}.json"
                    process = self.run_probe(self.stdio_command(output, mode))
                    self.assertEqual(process.returncode, 2)
                    record_text = output.read_text(encoding="utf-8")
                    record = json.loads(record_text)
                    self.assertEqual(record["status"], "failed")
                    self.assertEqual(record["failureCode"], "WP001_STDIO_PROBE_FAILED")
                    self.assertNotIn(sentinel, record_text + process.stdout + process.stderr)

    def test_null_mixed_malformed_and_wrong_runtime_responses_fail(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for mode in ("null", "mixed", "malformed-result", "wrong-version"):
                with self.subTest(mode=mode):
                    output = Path(temporary) / f"{mode}.json"
                    process = self.run_probe(self.stdio_command(output, mode))
                    self.assertEqual(process.returncode, 2, process.stderr)
                    record = json.loads(output.read_text(encoding="utf-8"))
                    self.assertEqual(record["status"], "failed")
                    self.assertIsNone(record["handshake"])

    def test_nonzero_child_after_initialize_fails(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "nonzero.json"
            process = self.run_probe(self.stdio_command(output, "nonzero"))
            self.assertEqual(process.returncode, 2)
            self.assertEqual(json.loads(output.read_text())["status"], "failed")

    def test_identity_is_validated_before_failed_diagnostic_publication(self) -> None:
        secret = "forbidden-identity-sentinel"
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "invalid.json"
            command = self.stdio_command(output)
            probe_index = command.index("probe-fixture-1")
            command[probe_index] = secret + "%"
            process = self.run_probe(command)
            self.assertEqual(process.returncode, 2)
            self.assertFalse(output.exists())
            self.assertNotIn(secret, process.stdout + process.stderr)

    def test_child_environment_excludes_secret_sentinel(self) -> None:
        secret_name = "SPACESUIT_WP001_CHILD_SECRET_SENTINEL"
        secret_value = "secret-value-must-not-cross-boundary"
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "environment.json"
            environment = dict(os.environ)
            environment[secret_name] = secret_value
            process = self.run_probe(
                self.stdio_command(output, server_arguments=["--forbid-env", secret_name]),
                env=environment,
            )
            self.assertEqual(process.returncode, 0, process.stderr)
            persisted = output.read_text(encoding="utf-8") + process.stdout + process.stderr
            self.assertNotIn(secret_name, persisted)
            self.assertNotIn(secret_value, persisted)

    def test_output_is_reserved_before_child_launch_and_commands_must_be_absolute(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for case in ("existing", "missing-parent"):
                with self.subTest(case=case):
                    marker = root / f"{case}-spawned"
                    if case == "existing":
                        output = root / "existing.json"
                        output.write_text("owner-data", encoding="utf-8")
                    else:
                        output = root / "missing" / "probe.json"
                    process = self.run_probe(
                        self.stdio_command(
                            output,
                            server_arguments=["--spawn-marker", str(marker)],
                        )
                    )
                    self.assertEqual(process.returncode, 2)
                    self.assertFalse(marker.exists(), "child ran before output preflight")
                    if case == "existing":
                        self.assertEqual(output.read_text(encoding="utf-8"), "owner-data")
                    else:
                        self.assertFalse(output.parent.exists())

            output = root / "relative-command.json"
            marker = root / "relative-command-spawned"
            command = self.stdio_command(
                output,
                server_arguments=["--spawn-marker", str(marker)],
            )
            command[command.index(sys.executable)] = Path(sys.executable).name
            process = self.run_probe(command)
            self.assertEqual(process.returncode, 2)
            self.assertFalse(marker.exists())
            record = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(record["status"], "failed")
            self.assertIsNone(record["executable"])

    def test_reserved_token_environment_names_cannot_reach_connector(self) -> None:
        reserved = (
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "WINDIR",
            "ComSpec",
            "TEMP",
            "TMP",
            "TMPDIR",
            "LANG",
            "LC_ALL",
        )
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name in reserved:
                with self.subTest(name=name):
                    output = root / f"reserved-{name.lower()}.json"
                    marker = root / f"reserved-{name.lower()}.spawned"
                    environment = dict(os.environ)
                    environment[name] = TOKEN
                    command = [
                        str(binary_path()),
                        "tunneled-websocket",
                        *self.identity_arguments(),
                        "--output",
                        str(output),
                        "--token-env",
                        name,
                        "--timeout-seconds",
                        "1",
                        "--",
                        sys.executable,
                        str(FAKE_CONNECTOR),
                        "127.0.0.1",
                        "9",
                        "--spawn-marker",
                        str(marker),
                    ]
                    process = self.run_probe(command, env=environment, timeout=5)
                    self.assertEqual(process.returncode, 2)
                    self.assertFalse(marker.exists())
                    self.assertFalse(output.exists())
                    self.assertNotIn(TOKEN, process.stdout + process.stderr)

    def test_mixed_case_path_token_name_uses_platform_environment_semantics(self) -> None:
        name = "Path"
        environment = self.token_environment()
        environment[name] = TOKEN
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "mixed-path.json"
            if os.name == "nt":
                command = [
                    str(binary_path()),
                    "websocket",
                    *self.identity_arguments(),
                    "--output",
                    str(output),
                    "--url",
                    "ws://127.0.0.1:9",
                    "--token-env",
                    name,
                    "--timeout-seconds",
                    "1",
                ]
                process = self.run_probe(
                    command,
                    env=environment,
                )
                self.assertEqual(process.returncode, 2)
                self.assertFalse(output.exists())
            else:
                _, host, port, fixture = start_websocket_server()
                command = [
                    str(binary_path()),
                    "tunneled-websocket",
                    *self.identity_arguments(),
                    "--output",
                    str(output),
                    "--token-env",
                    name,
                    "--timeout-seconds",
                    "5",
                    "--",
                    sys.executable,
                    str(FAKE_CONNECTOR),
                    host,
                    str(port),
                    "--forbid-env",
                    name,
                ]
                process = self.run_probe(command, env=environment)
                fixture.finish(self)
                self.assertEqual(process.returncode, 0, process.stderr)
                self.assertNotIn(TOKEN, output.read_text() + process.stdout + process.stderr)

    def test_timeout_kills_child_tree_and_descendant_handles(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for mode in ("stall", "timeout-descendant"):
                with self.subTest(mode=mode):
                    output = Path(temporary) / f"{mode}.json"
                    started = time.monotonic()
                    process = self.run_probe(
                        self.stdio_command(output, mode, timeout_seconds=1),
                        timeout=5,
                    )
                    elapsed = time.monotonic() - started
                    self.assertEqual(process.returncode, 2)
                    self.assertLess(elapsed, 3)
            output = Path(temporary) / "descendant-handle.json"
            started = time.monotonic()
            process = self.run_probe(self.stdio_command(output, "descendant-handle"), timeout=8)
            self.assertEqual(process.returncode, 0, process.stderr)
            self.assertLess(time.monotonic() - started, 5)

    @unittest.skipUnless(os.name == "nt", "Windows Job containment regression")
    def test_windows_job_contains_target_before_immediate_descendant_spawn(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for cleanup in ("timeout", "signal"):
                with self.subTest(cleanup=cleanup):
                    output = root / f"atomic-job-{cleanup}.json"
                    pid_file = root / f"atomic-job-{cleanup}.pids.json"
                    command = self.stdio_command(
                        output,
                        "stall",
                        timeout_seconds=5 if cleanup == "timeout" else 30,
                        server_arguments=[
                            "--immediate-descendant-pid-file",
                            str(pid_file),
                        ],
                    )
                    if cleanup == "timeout":
                        process = self.run_probe(command, timeout=9)
                    else:
                        running = subprocess.Popen(
                            command,
                            cwd=ROOT,
                            text=True,
                            encoding="utf-8",
                            errors="strict",
                            stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE,
                            creationflags=subprocess.CREATE_NEW_PROCESS_GROUP,
                        )
                        deadline = time.monotonic() + 5
                        while not pid_file.exists() and time.monotonic() < deadline:
                            time.sleep(0.02)
                        self.assertTrue(pid_file.exists(), "atomic Job fixture did not start")
                        running.send_signal(signal.CTRL_BREAK_EVENT)
                        stdout, stderr = running.communicate(timeout=6)
                        process = subprocess.CompletedProcess(
                            command,
                            running.returncode,
                            stdout,
                            stderr,
                        )
                    self.assertEqual(process.returncode, 2, process.stderr)
                    self.assertTrue(pid_file.exists(), "target did not spawn its descendant")
                    process_ids = json.loads(pid_file.read_text(encoding="ascii"))
                    for role, process_id in process_ids.items():
                        deadline = time.monotonic() + 3
                        while process_exists(process_id) and time.monotonic() < deadline:
                            time.sleep(0.02)
                        self.assertFalse(
                            process_exists(process_id),
                            f"{role} survived {cleanup} cleanup",
                        )

    def test_oversized_protocol_message_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "oversized.json"
            process = self.run_probe(
                self.stdio_command(output, "oversized", timeout_seconds=2),
                timeout=6,
            )
            self.assertEqual(process.returncode, 2)
            self.assertEqual(json.loads(output.read_text())["status"], "failed")

    def test_output_is_immutable_and_concurrent_publication_is_no_clobber(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "probe.json"
            output.write_text("owned\n", encoding="utf-8")
            process = self.run_probe(self.stdio_command(output))
            self.assertEqual(process.returncode, 2)
            self.assertEqual(output.read_text(encoding="utf-8"), "owned\n")

            schema = root / "schema"
            schema.mkdir()
            (schema / "schema.json").write_text("{}\n", encoding="utf-8")
            concurrent = root / "concurrent.json"
            command = [
                str(binary_path()),
                "schema-fingerprint",
                "--directory",
                str(schema),
                "--output",
                str(concurrent),
            ]
            processes = [
                subprocess.Popen(
                    command,
                    cwd=ROOT,
                    text=True,
                    encoding="utf-8",
                    errors="strict",
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                )
                for _ in range(6)
            ]
            results = [process.communicate(timeout=10) + (process.returncode,) for process in processes]
            self.assertEqual(sum(returncode == 0 for _, _, returncode in results), 1)
            self.assertEqual(json.loads(concurrent.read_text())["schema"], "spacesuit.wp001.schema-tree/v1")
            self.assertEqual(list(root.glob(".concurrent.json.tmp-*")), [])

    def test_schema_fingerprint_is_stable_sorted_unicode_and_bounded(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            schema = root / "schema"
            schema.mkdir()
            (schema / "z.json").write_text("{}\n", encoding="utf-8")
            (schema / "a.json").write_text('{"type":"object"}\n', encoding="utf-8")
            unicode_name = "\N{LATIN SMALL LETTER U WITH DIAERESIS}nicode.json"
            (schema / unicode_name).write_text('{"type":"null"}\n', encoding="utf-8")
            command = [str(binary_path()), "schema-fingerprint", "--directory", str(schema)]
            first = json.loads(self.run_probe(command).stdout)
            second = json.loads(self.run_probe(command).stdout)
            self.assertEqual(first, second)
            self.assertEqual(
                [item["path"] for item in first["files"]],
                ["a.json", "z.json", unicode_name],
            )

            oversized = root / "oversized"
            oversized.mkdir()
            with (oversized / "large.json").open("wb") as output:
                output.seek(16 * 1024 * 1024)
                output.write(b"x")
            rejected = self.run_probe(
                [str(binary_path()), "schema-fingerprint", "--directory", str(oversized)]
            )
            self.assertEqual(rejected.returncode, 2)

            outside = root / "outside.json"
            outside.write_text('{"secret":"outside"}\n', encoding="utf-8")
            linked = root / "linked-schema"
            linked.mkdir()
            try:
                (linked / "link.json").symlink_to(outside)
            except OSError:
                pass
            else:
                rejected = self.run_probe(
                    [str(binary_path()), "schema-fingerprint", "--directory", str(linked)]
                )
                self.assertEqual(rejected.returncode, 2)
                root_link = root / "schema-root-link"
                try:
                    root_link.symlink_to(schema, target_is_directory=True)
                except OSError:
                    pass
                else:
                    rejected = self.run_probe(
                        [
                            str(binary_path()),
                            "schema-fingerprint",
                            "--directory",
                            str(root_link),
                        ]
                    )
                    self.assertEqual(rejected.returncode, 2)

    def test_direct_websocket_cli_handshake(self) -> None:
        url, _, _, fixture = start_websocket_server()
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "websocket.json"
            process = self.run_probe(
                self.websocket_command(output, url),
                env=self.token_environment(),
            )
            self.assertEqual(process.returncode, 0, process.stderr)
            record = json.loads(output.read_text())
            self.assertEqual(record["status"], "passed")
            self.assertEqual(record["transport"], "websocket")
            self.assertNotIn(TOKEN, output.read_text() + process.stdout + process.stderr)
        fixture.finish(self)

    def test_schema_valid_initialize_fields_cannot_echo_bearer_token(self) -> None:
        replacements = {
            "codexHome": f"/fixture/{TOKEN}",
            "platformFamily": f"unix-{TOKEN}",
            "platformOs": f"linux-{TOKEN}",
            "userAgent": f"spacesuit-wp001-probe/0.147.0 {TOKEN}",
        }
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for field, value in replacements.items():
                with self.subTest(field=field):
                    response = initialize_response()
                    response["result"][field] = value  # type: ignore[index]
                    url, _, _, fixture = start_websocket_server(
                        response_value=response,
                        complete_close=False,
                    )
                    output = root / f"echo-{field}.json"
                    process = self.run_probe(
                        self.websocket_command(output, url),
                        env=self.token_environment(),
                    )
                    fixture.finish(self)
                    self.assertEqual(process.returncode, 2)
                    persisted = output.read_text(encoding="utf-8")
                    record = json.loads(persisted)
                    self.assertEqual(record["status"], "failed")
                    self.assertIsNone(record["handshake"])
                    self.assertFalse(record["secretValuePersisted"])
                    self.assertNotIn(TOKEN, persisted + process.stdout + process.stderr)

    def test_websocket_redirect_is_not_followed_and_cannot_leak_token(self) -> None:
        redirect = listen(socket.AF_INET)
        redirect_host, redirect_port = host_port(redirect)
        capture = listen(socket.AF_INET)
        capture_host, capture_port = host_port(capture)
        captured: list[bytes] = []

        def serve_redirect() -> None:
            with redirect:
                connection, _ = redirect.accept()
                with connection:
                    read_http_request(connection)
                    location = websocket_url(capture_host, capture_port)
                    connection.sendall(
                        (
                            "HTTP/1.1 302 Found\r\n"
                            f"Location: {location}\r\n"
                            "Content-Length: 0\r\n"
                            "Connection: close\r\n\r\n"
                        ).encode("ascii")
                    )

        def capture_redirect() -> None:
            with capture:
                capture.settimeout(5)
                try:
                    connection, _ = capture.accept()
                except TimeoutError:
                    return
                with connection:
                    captured.append(recv_until(connection, b"\r\n\r\n", 64 * 1024))

        redirect_fixture = FixtureThread(serve_redirect)
        capture_fixture = FixtureThread(capture_redirect)
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "redirect.json"
            process = self.run_probe(
                self.websocket_command(
                    output,
                    websocket_url(redirect_host, redirect_port),
                    timeout_seconds=2,
                ),
                env=self.token_environment(),
                timeout=6,
            )
            redirect_fixture.finish(self)
            capture_fixture.finish(self)
            self.assertEqual(process.returncode, 2)
            self.assertFalse(captured, "redirect target received an authenticated request")
            self.assertNotIn(TOKEN, output.read_text() + process.stdout + process.stderr)

    def test_websocket_handshake_obeys_absolute_deadline(self) -> None:
        url, fixture = start_stalled_handshake_server()
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "stalled.json"
            started = time.monotonic()
            process = self.run_probe(
                self.websocket_command(output, url, timeout_seconds=1),
                env=self.token_environment(),
                timeout=5,
            )
            self.assertEqual(process.returncode, 2)
            self.assertLess(time.monotonic() - started, 3)
        fixture.finish(self)

    def test_tunneled_websocket_cli_supports_ipv4_and_ipv6(self) -> None:
        for family, family_name in ((socket.AF_INET, "ipv4"), (socket.AF_INET6, "ipv6")):
            with self.subTest(family=family_name):
                _, host, port, fixture = start_websocket_server(family)
                with tempfile.TemporaryDirectory() as temporary:
                    output = Path(temporary) / f"tunneled-{family_name}.json"
                    command = [
                        str(binary_path()),
                        "tunneled-websocket",
                        *self.identity_arguments(),
                        "--output",
                        str(output),
                        "--token-env",
                        TOKEN_ENV,
                        "--loopback-family",
                        family_name,
                        "--timeout-seconds",
                        "5",
                        "--",
                        sys.executable,
                        str(FAKE_CONNECTOR),
                        host,
                        str(port),
                        "--forbid-env",
                        TOKEN_ENV,
                    ]
                    process = self.run_probe(command, env=self.token_environment(), timeout=10)
                    self.assertEqual(process.returncode, 0, process.stderr)
                    fixture.finish(self)
                    record = json.loads(output.read_text())
                    self.assertEqual(record["status"], "passed")
                    self.assertNotIn(TOKEN, output.read_text() + process.stdout + process.stderr)

    def test_one_shot_raw_tunnel_cli_is_protocol_opaque_and_secret_free(self) -> None:
        for family, family_name in ((socket.AF_INET, "ipv4"), (socket.AF_INET6, "ipv6")):
            with self.subTest(family=family_name):
                host, port, fixture = start_echo_server(family)
                with tempfile.TemporaryDirectory() as temporary:
                    output = Path(temporary) / f"endpoint-{family_name}.json"
                    command = [
                        str(binary_path()),
                        "raw-tunnel",
                        "--output",
                        str(output),
                        "--loopback-family",
                        family_name,
                        "--startup-timeout-seconds",
                        "5",
                        "--session-timeout-seconds",
                        "1800",
                        "--",
                        sys.executable,
                        str(FAKE_CONNECTOR),
                        host,
                        str(port),
                        "--forbid-env",
                        TOKEN_ENV,
                    ]
                    process = subprocess.Popen(
                        command,
                        cwd=ROOT,
                        text=True,
                        encoding="utf-8",
                        errors="strict",
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                        env=self.token_environment(),
                    )
                    self.assertIsNotNone(process.stdout)
                    records: queue.Queue[str] = queue.Queue()
                    reader = threading.Thread(target=lambda: records.put(process.stdout.readline()))
                    reader.start()
                    receipt_line = records.get(timeout=5)
                    reader.join(1)
                    receipt = json.loads(receipt_line)
                    self.assertEqual(receipt["schema"], "spacesuit.wp001.tunnel-endpoint/v1")
                    self.assertEqual(receipt["family"], family_name)
                    self.assertNotIn(TOKEN, receipt_line)
                    endpoint = urlparse(receipt["endpoint"])
                    payload = b"\x00raw-wp001-fake-client\xff"
                    with socket.create_connection((endpoint.hostname, endpoint.port), timeout=5) as client:
                        client.sendall(payload)
                        client.shutdown(socket.SHUT_WR)
                        echoed = bytearray()
                        while chunk := client.recv(4096):
                            echoed.extend(chunk)
                    self.assertEqual(bytes(echoed), payload)
                    process.wait(timeout=8)
                    stderr = process.stderr.read() if process.stderr is not None else ""
                    if process.stdout is not None:
                        process.stdout.close()
                    if process.stderr is not None:
                        process.stderr.close()
                    self.assertEqual(process.returncode, 0, stderr)
                    persisted = output.read_text(encoding="utf-8")
                    self.assertEqual(json.loads(persisted), receipt)
                    self.assertNotIn(TOKEN, persisted + stderr)
                    self.assertNotIn("raw-wp001-fake-client", persisted + stderr)
                fixture.finish(self)

    def test_raw_tunnel_signal_cancellation_reaps_connector(self) -> None:
        host, port, fixture = start_hold_server()
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "cancel-endpoint.json"
            pid_file = root / "connector.pid"
            command = [
                str(binary_path()),
                "raw-tunnel",
                "--output",
                str(output),
                "--startup-timeout-seconds",
                "5",
                "--session-timeout-seconds",
                "1800",
                "--",
                sys.executable,
                str(FAKE_CONNECTOR),
                host,
                str(port),
                "--pid-file",
                str(pid_file),
            ]
            creationflags = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0
            process = subprocess.Popen(
                command,
                cwd=ROOT,
                text=True,
                encoding="utf-8",
                errors="strict",
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                creationflags=creationflags,
            )
            self.assertIsNotNone(process.stdout)
            receipt = json.loads(process.stdout.readline())
            endpoint = urlparse(receipt["endpoint"])
            client = socket.create_connection((endpoint.hostname, endpoint.port), timeout=5)
            deadline = time.monotonic() + 5
            while not pid_file.exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertTrue(pid_file.exists(), "connector did not start")
            connector_pid = int(pid_file.read_text(encoding="ascii"))
            if os.name == "nt":
                process.send_signal(signal.CTRL_BREAK_EVENT)
            else:
                process.send_signal(signal.SIGTERM)
            process.wait(timeout=5)
            client.close()
            stderr = process.stderr.read() if process.stderr is not None else ""
            if process.stdout is not None:
                process.stdout.close()
            if process.stderr is not None:
                process.stderr.close()
            self.assertEqual(process.returncode, 2, stderr)
            deadline = time.monotonic() + 3
            while process_exists(connector_pid) and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertFalse(process_exists(connector_pid), "connector survived parent cancellation")
        fixture.finish(self)

    def test_one_shot_raw_tunnel_accepts_fake_official_websocket_client(self) -> None:
        _, host, port, fixture = start_websocket_server()
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "official-endpoint.json"
            command = [
                str(binary_path()),
                "raw-tunnel",
                "--output",
                str(output),
                "--startup-timeout-seconds",
                "5",
                "--session-timeout-seconds",
                "5",
                "--",
                sys.executable,
                str(FAKE_CONNECTOR),
                host,
                str(port),
                "--forbid-env",
                TOKEN_ENV,
            ]
            process = subprocess.Popen(
                command,
                cwd=ROOT,
                text=True,
                encoding="utf-8",
                errors="strict",
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                env=self.token_environment(),
            )
            self.assertIsNotNone(process.stdout)
            receipt_line = process.stdout.readline()
            receipt = json.loads(receipt_line)
            run_fake_official_client(receipt["endpoint"])
            process.wait(timeout=8)
            stderr = process.stderr.read() if process.stderr is not None else ""
            if process.stdout is not None:
                process.stdout.close()
            if process.stderr is not None:
                process.stderr.close()
            self.assertEqual(process.returncode, 0, stderr)
            persisted = output.read_text(encoding="utf-8")
            self.assertEqual(json.loads(persisted), receipt)
            self.assertNotIn(TOKEN, persisted + receipt_line + stderr)
        fixture.finish(self)

    def test_raw_tunnel_preserves_fake_auth_rejections_and_rotation(self) -> None:
        rotated = "wp001-rotated-current-token"
        scenarios = (
            ("missing", TOKEN, False, None, 401),
            ("wrong", TOKEN, False, "wp001-wrong-token", 401),
            ("expired", TOKEN, True, TOKEN, 401),
            ("replayed", TOKEN, True, TOKEN, 401),
            ("rotated-old", rotated, False, TOKEN, 401),
            ("rotated-current", rotated, False, rotated, 101),
        )
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name, accepted, reject_valid, supplied, status in scenarios:
                with self.subTest(name=name):
                    host, port, fixture = start_auth_websocket_server(accepted, reject_valid)
                    output = root / f"auth-{name}.json"
                    command = [
                        str(binary_path()),
                        "raw-tunnel",
                        "--output",
                        str(output),
                        "--startup-timeout-seconds",
                        "5",
                        "--session-timeout-seconds",
                        "5",
                        "--",
                        sys.executable,
                        str(FAKE_CONNECTOR),
                        host,
                        str(port),
                    ]
                    process = subprocess.Popen(
                        command,
                        cwd=ROOT,
                        text=True,
                        encoding="utf-8",
                        errors="strict",
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                    )
                    self.assertIsNotNone(process.stdout)
                    receipt_line = process.stdout.readline()
                    receipt = json.loads(receipt_line)
                    run_fake_official_client(receipt["endpoint"], supplied, status)
                    process.wait(timeout=8)
                    stderr = process.stderr.read() if process.stderr is not None else ""
                    if process.stdout is not None:
                        process.stdout.close()
                    if process.stderr is not None:
                        process.stderr.close()
                    self.assertEqual(process.returncode, 0, stderr)
                    persisted = output.read_text(encoding="utf-8")
                    for secret in (TOKEN, rotated, "wp001-wrong-token"):
                        self.assertNotIn(secret, persisted + receipt_line + stderr)
                    fixture.finish(self)


if __name__ == "__main__":
    unittest.main()
