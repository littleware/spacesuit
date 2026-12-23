"""Preview, start or follow a Spacesuit release from the source checkout."""
import argparse
import json
import sys
import time

import launch
from prepare import SOURCE, URL, git, plan
import publish
import stage
import version


WORKFLOW = "public-release.yml"
ROOT = f"repos/{SOURCE}"


def status(number):
    run = publish.api(f"{ROOT}/actions/runs/{number}")
    if (run["path"] != ".github/workflows/" + WORKFLOW or run["event"] != "workflow_dispatch"
            or run["head_branch"] != "main" or run["run_attempt"] != 1):
        raise ValueError("Expected the original Release Spacesuit run on main")
    state = run["status"]
    if state == "completed":
        if run["conclusion"] != "success":
            raise ValueError(f"Release {number} ended with {run['conclusion']}")
        jobs = publish.api(f"{ROOT}/actions/runs/{number}/jobs?per_page=100")["jobs"]
        if {j["name"] for j in jobs if j["conclusion"] == "success"} != {"draft", "publish"}:
            raise ValueError("The run did not complete both release jobs")
    if state == "waiting":
        pending = publish.api(f"{ROOT}/actions/runs/{number}/pending_deployments")
        if [p["environment"]["name"] for p in pending] != [launch.ENVIRONMENT]:
            raise ValueError("Unexpected release approval request")
    return state


def follow(number, watch, *, attached=False):
    if not attached:
        print(f"{URL}/actions/runs/{number}", flush=True)
    previous = None
    while True:
        state = status(number)
        if state != previous:
            print(state, flush=True)
            if state == "waiting":
                print(f"Review the draft at {URL}/releases and approve or reject "
                      f"{launch.ENVIRONMENT} on the run page.", flush=True)
                review = release_info(launch.main_sha(SOURCE))
                print(json.dumps(review, indent=2), flush=True)
            if state == "completed":
                print(f"Verified publication and Homebrew delivery. {URL}/releases", flush=True)
        if not watch or state == "completed":
            return
        previous = state
        time.sleep(30)


def release_info(base):
    records = stage.api(ROOT + "/releases?per_page=100", paginate=True)
    matches = [r for r in records if (r["draft"] or r["prerelease"]) and r["target_commitish"] == base]
    if len(matches) != 1:
        raise ValueError("No unique draft or prerelease. Inspect the original run for its candidate ID.")
    release = matches[0]
    assets = stage.api(f"{ROOT}/releases/{release['id']}/assets?per_page=100", paginate=True)
    checksums = [a["digest"] for a in assets if a["name"] == "SHA256SUMS" and a["state"] == "uploaded"]
    matches = [a for a in assets if a["name"] == "release.json" and a["state"] == "uploaded"]
    if len(matches) != 1:
        raise ValueError("Incomplete upload. Use the candidate ID from the original run.")
    data = json.loads(stage.gh("api", "--hostname", "github.com", "-H", "Accept: application/octet-stream",
                               f"{ROOT}/releases/assets/{matches[0]['id']}"))
    if data["sourceRevision"] != base or "v" + data["version"] != release["tag_name"]:
        raise ValueError("The release metadata differs from current main")
    return dict(source=base, version=data["version"], candidate=launch.run_id(data["candidateRun"]),
                attempt=launch.run_id(data["candidateAttempt"]), checksum=checksums[0] if len(checksums) == 1 else None,
                codex=data["codexRelease"], draft=release.get("html_url", URL + "/releases"))


def drive(args):
    if args.command in ("status", "watch"):
        return follow(args.run, args.command == "watch")

    base = launch.main_sha(SOURCE)
    if ((args.command != "preview" and git("rev-parse", "HEAD").strip() != base)
            or (args.base and args.base != base)):
        raise ValueError("Use the current littleware/spacesuit main and refresh the release preview")
    inputs = {"expected_base": base}
    if args.command == "resume":
        number = args.candidate or release_info(base)["candidate"]
        run = publish.api(f"{ROOT}/actions/runs/{number}")
        if (run["head_sha"] != base or run["conclusion"] != "success"
                or run["path"] != ".github/workflows/release-candidate.yml"
                or run["head_branch"] != "main" or run["event"] != "workflow_dispatch"):
            raise ValueError("Expected the original successful candidate on current main")
        inputs["resume_candidate"] = str(number)
    else:
        body = sys.stdin.read().strip() if args.notes_stdin else ""
        if args.notes_stdin and (not body or not args.base):
            raise ValueError("Pass the reviewed base and nonempty Markdown sections together")
        proposed = plan(base, args.version, body)
        files = version.version_files(proposed)
        if args.command == "preview":
            print(json.dumps({"source": base, "previous": proposed.previous or None,
                              "version": proposed.version, "versionFiles": sorted(files)}))
            print(proposed.notes)
            return
        inputs.update(version=proposed.version, notes=body)

    if git("status", "--porcelain"):
        raise ValueError("Start from a clean checkout of source main")
    for repo in (SOURCE, publish.TAP):
        info = publish.api(f"repos/{repo}")
        if info["private"] is not False or info["visibility"] != "public":
            raise ValueError("Both repositories must already be public. Only preview is available.")
    runs = publish.api(f"{ROOT}/actions/workflows/{WORKFLOW}/runs?event=workflow_dispatch&branch=main&per_page=100")
    if any(r["status"] != "completed" for r in runs["workflow_runs"]):
        raise ValueError("A release is active. Follow that run instead of starting another.")
    return launch.dispatch(SOURCE, WORKFLOW, inputs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("preview", "start", "resume"):
        cmd = commands.add_parser(name)
        cmd.add_argument("--base", help="Expected full source SHA from the preview")
        if name == "resume":
            cmd.add_argument("--candidate", type=launch.run_id, help="For recovery before release.json uploaded")
        else:
            cmd.add_argument("--version", default="auto", help="auto, patch, minor, major or X.Y.Z")
            cmd.add_argument("--notes-stdin", action="store_true", help="Read curated Markdown sections from stdin")
    for name in ("status", "watch"):
        commands.add_parser(name).add_argument("run", type=launch.run_id)
    try:
        number = drive(parser.parse_args())
        if number:
            follow(number, watch=True, attached=True)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"Release stopped: {error}\n")


if __name__ == "__main__":
    main()
