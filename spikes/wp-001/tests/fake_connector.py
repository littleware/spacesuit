#!/usr/bin/env python3
"""Protocol-opaque stdio-to-TCP connector fixture for the WP-001 raw tunnel."""

from __future__ import annotations

import argparse
import os
from pathlib import Path
import socket
import sys
import threading


def copy_stdin(
    connection: socket.socket,
    failures: list[int],
) -> None:
    try:
        while chunk := sys.stdin.buffer.read1(64 * 1024):
            connection.sendall(chunk)
        connection.shutdown(socket.SHUT_WR)
    except (BrokenPipeError, ConnectionError, OSError):
        failures.append(91)


def copy_socket(
    connection: socket.socket,
    failures: list[int],
) -> None:
    try:
        while chunk := connection.recv(64 * 1024):
            sys.stdout.buffer.write(chunk)
            sys.stdout.buffer.flush()
    except (BrokenPipeError, ConnectionError, OSError):
        failures.append(92)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("host")
    parser.add_argument("port", type=int)
    parser.add_argument("--forbid-env", action="append", default=[])
    parser.add_argument("--spawn-marker")
    parser.add_argument("--pid-file")
    args = parser.parse_args()
    if args.spawn_marker is not None:
        Path(args.spawn_marker).write_text("spawned", encoding="utf-8")
    if args.pid_file is not None:
        Path(args.pid_file).write_text(str(os.getpid()), encoding="ascii")
    if any(name in os.environ for name in args.forbid_env):
        return 90

    with socket.create_connection((args.host, args.port), timeout=5) as connection:
        connection.settimeout(None)
        failures: list[int] = []
        inbound = threading.Thread(target=copy_stdin, args=(connection, failures))
        outbound = threading.Thread(target=copy_socket, args=(connection, failures))
        inbound.start()
        outbound.start()
        inbound.join()
        outbound.join()
    return failures[0] if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
