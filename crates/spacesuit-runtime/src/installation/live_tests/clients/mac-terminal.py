"""WP-026 Mac terminal adapters. Terminal contents stay in bounded memory.

Requires Python 3 and pyte 0.8.2 in a disposable test environment. The caller
verifies remote process identity, useful work and thread history independently.
No RPC request is substituted for terminal input.
"""
import argparse
import errno
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import shlex
import signal
import struct
import sys
import termios
import time
import uuid


class Terminal:
    def __init__(self, argv, cwd):
        read, write = os.pipe()
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.close(write)
            os.read(read, 1)
            os.close(read)
            os.chdir(cwd)
            os.environ["TERM"] = "xterm-256color"
            os.execvp(argv[0], argv)
        os.close(read)
        self.code = None
        self.resize(45, 160)
        os.write(write, b"1")
        os.close(write)
        self.raw = b""
        self.screen = None
        self.stream = None

    def resize(self, rows, columns):
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))

    def exited(self):
        if self.code is None:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.code = os.waitstatus_to_exitcode(status)
        return self.code is not None

    def pump(self):
        if select.select([self.fd], [], [], 0.03)[0]:
            try:
                data = os.read(self.fd, 65536)
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
                data = b""
            self.raw = (self.raw + data)[-262144:]
            if self.stream:
                self.stream.feed(data)

    def send(self, text):
        os.write(self.fd, text.encode())

    def wait(self, predicate, seconds):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            self.pump()
            value = predicate()
            if value:
                return value
            if self.exited():
                raise RuntimeError("client-exited")
        raise RuntimeError("deadline")

    def finish(self, seconds):
        deadline = time.monotonic() + seconds
        while not self.exited() and time.monotonic() < deadline:
            self.pump()
        if not self.exited():
            raise RuntimeError("exit-deadline")

    def close(self):
        forced = not self.exited()
        if forced:
            assert os.getpgid(self.pid) == self.pid
        os.close(self.fd)
        if forced:
            # Darwin may still be completing terminal hangup. Drain that
            # transition before escalation, without an unbounded waitpid.
            deadline = time.monotonic() + 2
            while not self.exited() and time.monotonic() < deadline:
                time.sleep(0.01)
            # The unreaped child owns this dedicated session/process group.
            if not self.exited():
                try:
                    os.killpg(self.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            deadline = time.monotonic() + 5
            while not self.exited() and time.monotonic() < deadline:
                time.sleep(0.01)
            if not self.exited():
                raise RuntimeError("cleanup-deadline")
        return forced

    def emulate(self):
        import pyte

        terminal = self

        class Screen(pyte.HistoryScreen):
            def write_process_input(self, data):
                terminal.send(data)

        self.screen = Screen(160, 45, history=160)
        self.stream = pyte.ByteStream(self.screen)

    def snapshot(self):
        lines = [line.rstrip() for line in self.screen.display]
        cursor = self.screen.cursor.y
        history = ["".join(row[x].data for x in range(160)).rstrip()
                   for row in self.screen.history.top]
        return "\n".join(history + lines), "\n".join(lines[max(0, cursor - 3):cursor + 6]), lines[cursor]


def resize_test(args, result):
    nonce = uuid.uuid4().hex
    remote = f'''set -eu
test -t 0 && test -t 1
printf 'SS_TTY_{nonce}_BEFORE %s %s\\n' "$$" "$(stty size)"
i=0
while [ "$i" -lt 400 ]; do
  size="$(stty size)"
  if [ "$size" = '42 152' ]; then
    printf 'SS_TTY_{nonce}_AFTER %s %s\\n' "$$" "$size"
    exit 0
  fi
  i=$((i+1)); sleep 0.05
done
exit 1'''
    terminal = Terminal(["ssh", "-tt", "-o", "BatchMode=yes", "-o", "ConnectTimeout=30",
                         "-o", "ControlMaster=no", "-o", "ControlPath=none", "-o", "ControlPersist=no",
                         args.alias, "/bin/sh -c " + shlex.quote(remote)], args.cwd)
    try:
        def size(phase):
            pattern = f"SS_TTY_{nonce}_{phase} ([0-9]+) ([0-9]+) ([0-9]+)".encode()
            match = re.search(pattern, terminal.raw)
            return [int(value) for value in match.groups()] if match else None
        before = terminal.wait(lambda: size("BEFORE"), 60)
        assert before[1:] == [45, 160]
        terminal.resize(42, 152)
        after = terminal.wait(lambda: size("AFTER"), 25)
        assert after == [before[0], 42, 152]
        terminal.finish(5)
        assert terminal.code == 0
        result.update(initial=before[1:], resized=after[1:], sameShell=True, passed=True)
    finally:
        result["forcedCleanup"] = terminal.close()
        if result["forcedCleanup"]:
            result["passed"] = False


def cancel_test(args, result):
    terminal = Terminal([args.cli] + json.loads(args.arguments), args.cwd)
    try:
        terminal.wait(lambda: Path(args.trigger).exists(), 180)
        # A terminal-generated interrupt reaches the foreground process group.
        assert os.tcgetpgrp(terminal.fd) == terminal.pid
        terminal.send("\x03")
        result["signalSent"] = True
        terminal.finish(20)
        result.update(exitCode=terminal.code, passed=terminal.code != 0)
    finally:
        result["forcedCleanup"] = terminal.close()
        if result["forcedCleanup"]:
            result["passed"] = False


def console_test(args, result):
    start = time.monotonic()
    terminal = Terminal([args.cli, "launch", "--connect", "--registered-project", args.project,
                         "--", "resume", args.thread, "--no-alt-screen", "-c",
                         'tui.status_line=["thread-id"]', "-c", "check_for_update_on_startup=false"], args.cwd)
    terminal.emulate()
    result.update(client="codex", stage="attach", promptSubmitted=False, completionObserved=False)
    mode = r"Plan mode(?: \(shift\+tab to cycle\))?(?: · IDE context)?|IDE context"
    right = r"(?:Vim: (?:Insert|Normal)(?: \| (?:" + mode + r"))?|" + mode + ")"
    identity = re.compile(r"(?m)^[ \t]*" + re.escape(args.thread) + r"(?:[ \t]+" + right + r")?[ \t]*$")
    waiting = re.compile("Resuming session…|Forking session…|Booting MCP server:|Starting MCP servers|Reconnecting to server…|Reconnect failed|MCP startup incomplete")
    try:
        def ready():
            _, footer, line = terminal.snapshot()
            if line == "Set up Codex Remote pairing when ready? [y/N]" and not result.get("pairingDeclined"):
                terminal.send("N\r")
                result["pairingDeclined"] = True
            composer = bool(re.match(r"^\s*›", line))
            configured = bool(identity.search(footer))
            result.update(
                composerSeen=composer,
                configuredThreadSeen=result.get("configuredThreadSeen", False) or configured,
            )
            return composer and configured and not waiting.search(footer)

        def submit(text):
            terminal.send(text)
            terminal.wait(lambda: bool(re.fullmatch(r"\s*›\s*" + re.escape(text) + r"\s*", terminal.snapshot()[2])), 10)
            terminal.send("\r")

        terminal.wait(ready, 60)
        if not args.prompt:
            # The initial footer permits input. A newly rendered /status card
            # plus the current composer proves the measured attachment boundary.
            # Mac keeps POSIX paths unchanged; the native Remote invocation
            # selects /workspace. Only the Windows adapter maps a host alias.
            directory = "/workspace"
            status = re.compile(
                r"(?m)^.*\bDirectory:\s+" + re.escape(directory)
                + r"\s*[│┃║]?\s*$\n(?:(?![^\n]*\b(?:Directory|Session):)[^\n]*\n){0,16}"
                + r"[^\n]*\bSession:\s+" + re.escape(args.thread) + r"\b"
            )
            previous = len(status.findall(terminal.snapshot()[0]))
            submit("/status")
            result["statusRequested"] = True
            def status_ready():
                text, footer, line = terminal.snapshot()
                fresh = len(status.findall(text)) > previous
                composer = bool(re.match(r"^\s*›", line))
                result.update(
                    directoryFieldSeen=bool(re.search(r"\bDirectory:", text)),
                    expectedDirectoryFieldSeen=bool(re.search(r"\bDirectory:\s+/workspace\s*[│┃║]?\s*$", text, re.M)),
                    expectedSessionFieldSeen=bool(re.search(r"\bSession:\s+" + re.escape(args.thread) + r"\b", text)),
                    freshStatusCardSeen=fresh,
                    composerSeen=composer,
                    threadInFooter=args.thread in footer,
                    cursorRow=terminal.screen.cursor.y,
                    threadViewportRows=[i for i, row in enumerate(terminal.screen.display) if args.thread in row],
                )
                # The newly rendered exact Session field now supplies identity,
                # as in the Windows adapter; /status can replace the UUID footer.
                return composer and fresh and not waiting.search(footer)
            terminal.wait(status_ready, 60)
        result.update(readyMs=round((time.monotonic()-start)*1000, 3), stage="continue")
        if args.prompt:
            # Useful continuation is independently checked by the Rust observer.
            submit(args.prompt)
            result["promptSubmitted"] = True
            def completed():
                path = Path(args.completion)
                state = path.read_text() if path.exists() else ""
                if state == "abort":
                    raise RuntimeError("continuation-aborted")
                return state == "complete"
            terminal.wait(completed, 240)
            result["completionObserved"] = True
        result.update(passed=True, stage="complete")
        terminal.send("\x03")
        time.sleep(0.2)
        terminal.send("\x03")
        terminal.finish(10)
    finally:
        result["forcedCleanup"] = terminal.close()
        if result["forcedCleanup"]:
            result["passed"] = False


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["resize", "cancel", "console"])
    for name in ["cli", "alias", "arguments", "trigger", "project", "thread", "prompt", "completion"]:
        parser.add_argument("--" + name)
    parser.add_argument("--cwd", required=True)
    parser.add_argument("--result", required=True)
    args = parser.parse_args()
    assert sys.platform == "darwin" and not Path(args.result).exists()
    result = {"passed": False, "forcedCleanup": False}
    try:
        {"resize": resize_test, "cancel": cancel_test, "console": console_test}[args.mode](args, result)
    except Exception as error:
        # Neither terminal bytes nor exception messages cross this boundary.
        result.update(passed=False, failure=type(error).__name__)
        if isinstance(error, RuntimeError) and str(error) in {
            "client-exited", "deadline", "exit-deadline", "continuation-aborted"
        }:
            result["failureCode"] = str(error)
    with open(args.result, "x") as output:
        json.dump(result, output)
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
