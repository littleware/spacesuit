#!/usr/bin/env python3
"""Deterministic JSONL fixture for the WP-001 native Rust diagnostic probe."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time


MAX_PROTOCOL_MESSAGE_BYTES = 8 * 1024 * 1024


def emit(value: object) -> None:
    sys.stdout.write(json.dumps(value, separators=(",", ":"), sort_keys=True) + "\n")
    sys.stdout.flush()


def response(runtime_version: str) -> dict[str, object]:
    return {
        "id": 1,
        "result": {
            "codexHome": "/fixture/codex-home",
            "platformFamily": "unix",
            "platformOs": "linux",
            "userAgent": f"spacesuit-wp001-probe/{runtime_version} (fixture)",
        },
    }


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--mode",
        default="success",
        choices=(
            "success",
            "non-json",
            "error",
            "null",
            "mixed",
            "malformed-result",
            "wrong-version",
            "nonzero",
            "stall",
            "timeout-descendant",
            "descendant-handle",
            "oversized",
        ),
    )
    parser.add_argument("--runtime-version", default="0.147.0")
    parser.add_argument("--forbid-env", action="append", default=[])
    parser.add_argument("--spawn-marker")
    parser.add_argument("--immediate-descendant-pid-file")
    return parser.parse_args()


def spawn_descendant(*, separate_console_group: bool = False) -> subprocess.Popen[bytes]:
    creationflags = (
        subprocess.CREATE_NEW_PROCESS_GROUP
        if os.name == "nt" and separate_console_group
        else 0
    )
    return subprocess.Popen(
        [sys.executable, "-c", "import time; time.sleep(30)"],
        stdin=subprocess.DEVNULL,
        creationflags=creationflags,
    )


def main() -> int:
    args = parse_args()
    descendant: subprocess.Popen[bytes] | None = None
    if args.immediate_descendant_pid_file is not None:
        descendant = spawn_descendant(separate_console_group=True)
        Path(args.immediate_descendant_pid_file).write_text(
            json.dumps(
                {"targetPid": os.getpid(), "descendantPid": descendant.pid},
                separators=(",", ":"),
            ),
            encoding="ascii",
        )
    if args.spawn_marker is not None:
        Path(args.spawn_marker).write_text("spawned", encoding="utf-8")
    if any(name in os.environ for name in args.forbid_env):
        return 90

    if args.mode in ("timeout-descendant", "descendant-handle"):
        descendant = spawn_descendant()

    request_line = sys.stdin.readline()
    if not request_line:
        return 3
    if args.mode in ("stall", "timeout-descendant"):
        time.sleep(30)
        return 0
    if args.mode == "non-json":
        sys.stdout.write("not-json\n")
        sys.stdout.flush()
        return 0
    if args.mode == "oversized":
        sys.stdout.buffer.write(b"x" * (MAX_PROTOCOL_MESSAGE_BYTES + 4096))
        sys.stdout.buffer.flush()
        time.sleep(30)
        return 0

    request = json.loads(request_line)
    if request.get("method") != "initialize" or request.get("id") != 1:
        return 4
    if request.get("params", {}).get("capabilities", {}).get("experimentalApi") is not False:
        return 5
    client_info = request.get("params", {}).get("clientInfo", {})
    if client_info.get("name") != "spacesuit-wp001-probe":
        return 7

    if args.mode == "error":
        emit({"id": 1, "error": {"code": -32000, "message": "fixture rejection"}})
        return 0
    if args.mode == "null":
        emit({"id": 1, "result": None})
        return 0
    if args.mode == "mixed":
        mixed = response(args.runtime_version)
        mixed["error"] = {"code": -32000, "message": "fixture rejection"}
        emit(mixed)
        return 0
    if args.mode == "malformed-result":
        emit({"id": 1, "result": {"codexHome": "/fixture/codex-home"}})
        return 0
    if args.mode == "wrong-version":
        emit(response("0.146.0"))
        return 0

    emit(response(args.runtime_version))
    initialized_line = sys.stdin.readline()
    if not initialized_line:
        return 8
    initialized = json.loads(initialized_line)
    if initialized.get("method") != "initialized":
        return 6
    if args.mode == "nonzero":
        return 42
    if descendant is not None:
        # The probe owns and must terminate this inherited-handle descendant.
        return 0
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
