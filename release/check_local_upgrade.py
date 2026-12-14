"""Check a clean main checkout before replacing a local Spacesuit source build."""

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SERVICES = ("spacesuit-runtime-controller", "spacesuit-radio-hub", "spacesuit-codex-image-builder")
REVISION = r"[0-9a-f]{12,64}"


def run(*args, allowed=(0,)):
    result = subprocess.run(args, cwd=ROOT, capture_output=True, text=True, timeout=60)
    if result.returncode not in allowed:
        raise ValueError(f"{args[0]} {args[1]} failed. Check the selected installation and source history.")
    return result.stdout.strip()


def git(*args, **kwargs):
    return run("git", *args, **kwargs)


def installed():
    version = run("spacesuit", "--version")
    match = re.search(rf"\brevision=({REVISION})(?:\s|$)", version)
    if not match or "-dirty" in version:
        raise ValueError("Cannot identify a clean installed CLI revision.")
    revisions = {"cli": match[1]}
    names = run("docker", "ps", "--all", "--format", "{{.Names}}").splitlines()
    for name in SERVICES:
        if name not in names:
            print(f"{name} absent from selected Docker engine")
            continue
        # Read the immutable image used by the container, never its environment.
        image, tag = run("docker", "inspect", "--type", "container", "--format",
                         "{{.Image}} {{.Config.Image}}", name).split()
        label = run("docker", "image", "inspect", "--format",
                    '{{with .Config.Labels}}{{index . "org.opencontainers.image.revision"}}{{end}}', image)
        legacy = re.search(rf":local-({REVISION})$", tag)
        if label and legacy and not label.startswith(legacy[1]):
            raise ValueError(f"{name} image label and source tag disagree.")
        revisions[name] = label or (legacy[1] if legacy else "")
    return revisions


def candidate():
    if git("status", "--porcelain", "--untracked-files=all"):
        raise ValueError("Build from a clean checkout.")
    head = git("rev-parse", "HEAD")
    if git("ls-remote", "--exit-code", "origin", "refs/heads/main").split()[0] != head:
        raise ValueError("Candidate differs from the current origin main.")
    return head


def check(head, revisions):
    print(f"Candidate {head}")
    clean = True
    for name, revision in revisions.items():
        if not re.fullmatch(REVISION, revision) or not revision.strip("0"):
            raise ValueError(f"Unknown source revision for {name}.")
        source = git("rev-parse", "--verify", revision + "^{commit}")
        print(f"{name} {source}")
        # Squash merges have different parents. Compare the resulting tree,
        # including additions and deletions, without switching branches.
        tree = git("merge-tree", "--write-tree", head, source, allowed=(0, 1)).splitlines()[0]
        changes = git("diff", "--name-status", head, tree)
        if changes:
            clean = False
            print("Review outstanding or conflicting changes before replacing this component.")
            print(changes)
    return clean


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--component", action="append", default=[], metavar="NAME=REVISION",
                        help="also check a separately installed component or image")
    args = parser.parse_args()
    try:
        head = candidate()
        revisions = installed()
        for component in args.component:
            name, _, revision = component.partition("=")
            if not re.fullmatch(r"[\w.-]+", name) or name in revisions:
                raise ValueError("Use a unique component name.")
            revisions[name] = revision
        return 0 if check(head, revisions) else 1
    except (ValueError, OSError, subprocess.TimeoutExpired) as exc:
        print(f"Cannot verify upgrade. {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
