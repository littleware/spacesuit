"""Run the actual Mac VS Code extension host with bounded, private output."""
import json
import os
import signal
import subprocess
import sys
import time

assert sys.platform == "darwin"
environment = dict(os.environ)
if environment["SPACESUIT_K10_NODE"] == "1":
    environment["ELECTRON_RUN_AS_NODE"] = "1"
else:
    environment.pop("ELECTRON_RUN_AS_NODE", None)
arguments = [environment["SPACESUIT_K10_CODE"]] + json.loads(environment["SPACESUIT_K10_ARGS"])
child = subprocess.Popen(arguments, env=environment, stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         start_new_session=True)
natural = False
try:
    code = child.wait(timeout=300)
    natural = True
except subprocess.TimeoutExpired:
    # An unreaped leader pins this invocation's dedicated process group.
    assert os.getpgid(child.pid) == child.pid
    os.killpg(child.pid, signal.SIGKILL)
    code = child.wait(timeout=5)

deadline = time.monotonic() + 10
closed = False
while time.monotonic() < deadline:
    groups = subprocess.check_output(["ps", "-axo", "pgid="], timeout=5)
    if str(child.pid).encode() not in groups.split():
        closed = True
        break
    time.sleep(0.1)
print(json.dumps({"natural": natural, "exitCode": code, "closed": closed}))
sys.exit(0 if closed else 1)
