"""Generate the locked workspace notices before signing a native package."""
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time


RELEASE = Path(__file__).resolve().parent
TRANSIENT = re.compile(r"failed to send request: http status: (?:429|500|502|503|504)\b")


def generate(tool, destination):
    with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
        for attempt, delay in enumerate((5, 15, None)):
            # Never validate or package a previous attempt's partial output.
            output = Path(temp) / f"notices-{attempt}.txt"
            result = subprocess.run([
                tool, "generate", "--manifest-path", RELEASE.parent / "Cargo.toml",
                "--workspace", "--all-features", "--locked", "--fail",
                "--config", RELEASE / "about.toml", "--output-file", output,
                RELEASE / "third-party-notices.hbs",
            ], stdout=sys.stderr, stderr=subprocess.PIPE)
            log = result.stderr.decode("utf-8", errors="replace")
            print(log, end="", file=sys.stderr)
            if result.returncode:
                raise ValueError("Dependency notice generation failed")

            # cargo-about can warn about missing license text and still exit zero.
            failures = [line for line in log.splitlines()
                        if "failed to validate all files specified in clarification" in line]
            if failures:
                if delay is None or not all(TRANSIENT.search(line) for line in failures):
                    raise ValueError("Dependency license verification failed")
                print(f"Retrying license downloads in {delay} seconds", file=sys.stderr)
                time.sleep(delay)
                continue
            text = output.read_text(encoding="utf-8")
            if not text.strip() or "<copyright holders>" in text:
                raise ValueError("Dependency notices are empty or contain unresolved copyright attributions")
            output.replace(destination)
            return


if __name__ == "__main__":
    try:
        generate(sys.argv[1], Path(sys.argv[2]))
    except (OSError, ValueError) as error:
        sys.exit(f"Dependency notices: {error}")
