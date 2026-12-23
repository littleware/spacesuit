"""Orchestrate one main build, a reviewed draft and a verified tap handoff."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import time

from prepare import FIRST_CODEX, SOURCE, URL, check_notes, plan, workspace_version
import public
import publish
import version as workspace

TAP = publish.TAP
ENVIRONMENT = "release-publication"


def run_id(value):
    if not re.fullmatch(r"[1-9][0-9]*", str(value)):
        raise ValueError("A positive workflow run ID is required")
    return int(value)


def main_sha(repo):
    sha = publish.api(f"repos/{repo}/commits/main", tap=repo == TAP)["sha"]
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise ValueError("Invalid main revision")
    return sha


def preflight(*, approved=False, revision=None):
    env = os.environ
    if (env["GITHUB_REPOSITORY"] != SOURCE or env["GITHUB_REF"] != "refs/heads/main"
            or env["GITHUB_EVENT_NAME"] != "workflow_dispatch" or env["GITHUB_RUN_ATTEMPT"] != "1"):
        raise ValueError("Start a fresh Release Spacesuit workflow on main")
    for repo in (SOURCE, TAP):
        info = publish.api(f"repos/{repo}", tap=repo == TAP)
        if info.get("private") is not False or info.get("visibility") != "public":
            raise ValueError("Both repositories must already be public")
    if main_sha(SOURCE) != (revision or env["GITHUB_SHA"]):
        raise ValueError("Source main moved")
    signing = publish.api(f"repos/{SOURCE}/environments/release-signing")
    if any(rule["type"] == "required_reviewers" for rule in signing["protection_rules"]):
        raise ValueError("Signing would request an additional review before the draft")
    environment = publish.api(f"repos/{SOURCE}/environments/{ENVIRONMENT}")
    if not any(rule["type"] == "required_reviewers" and rule.get("reviewers")
               for rule in environment["protection_rules"]):
        raise ValueError("Configure a required release-publication reviewer first")
    if approved:
        reviews = publish.api(f"repos/{SOURCE}/actions/runs/{run_id(env['GITHUB_RUN_ID'])}/approvals")
        decisions = [r["state"] for r in reviews if any(
            e["id"] == environment["id"] and e["name"] == ENVIRONMENT for e in r["environments"])]
        if decisions != ["approved"]:
            raise ValueError("Expected one approval for this run and publication environment")
    return main_sha(TAP)


def dispatch(repo, workflow, inputs, branch="main"):
    response = publish.api(f"repos/{repo}/actions/workflows/{workflow}/dispatches",
                           body={"ref": branch, "inputs": inputs}, method="POST", tap=repo == TAP)
    number = run_id(response["workflow_run_id"])
    print(f"https://github.com/{repo}/actions/runs/{number}", flush=True)
    return number


def wait(repo, workflow, number, revision, minutes, branch="main"):
    deadline = time.monotonic() + minutes * 60
    while True:
        run = publish.api(f"repos/{repo}/actions/runs/{run_id(number)}", tap=repo == TAP)
        if (run["head_sha"] != revision or run["head_branch"] != branch
                or run["path"] != ".github/workflows/" + workflow or run["event"] != "workflow_dispatch"):
            raise ValueError("Unexpected workflow or revision")
        if run["status"] == "completed":
            if run["conclusion"] != "success":
                raise ValueError(f"{workflow} run {number} failed or was cancelled")
            return run_id(run["run_attempt"])
        if time.monotonic() >= deadline:
            return None
        time.sleep(20)


def output(name, value):
    with open(os.environ["GITHUB_OUTPUT"], "a") as stream:
        print(name + "=" + json.dumps(value, separators=(",", ":")), file=stream)


def download(number, attempt, assets):
    publish.command("gh", "run", "download", str(number), "--repo", SOURCE,
                    "--name", f"spacesuit-release-{number}-{attempt}", "--dir", str(assets))


def arguments(frozen, directory):
    return argparse.Namespace(repository=SOURCE, revision=frozen["revision"], assets=directory,
                             candidate_run=frozen["candidate"], checksums_sha256=frozen["checksum"],
                             tap_repository=TAP, tap_head="", tap_run=0, stage_only=True, execute=False)


def check_version(branch, head):
    number = dispatch(SOURCE, "check.yml", {}, branch)
    attempt = wait(SOURCE, "check.yml", number, head, 45, branch)
    if not attempt:
        raise ValueError("Version checks timed out")
    jobs = publish.api(f"repos/{SOURCE}/actions/runs/{number}/attempts/{attempt}/jobs?per_page=100")["jobs"]
    if [job["conclusion"] for job in jobs if job["name"] == "check"] != ["success"]:
        raise ValueError("The complete version checks must pass")


def prepare(directory, resume):
    tap = preflight()
    base = revision = os.environ["GITHUB_SHA"]
    if os.environ.get("EXPECTED_BASE") and os.environ["EXPECTED_BASE"] != base:
        raise ValueError("The source changed after the agent prepared the release")
    request = os.environ.get("RELEASE_VERSION") or "auto"
    body = os.environ.get("RELEASE_BODY", "")
    if resume:
        if request != "auto" or body:
            raise ValueError("A retry must reuse the version and notes in the original candidate")
        expected_version, expected_notes = workspace_version(base), None
        number = run_id(resume)
    else:
        proposed = plan(base, request, body)
        expected_version, expected_notes = proposed.version, proposed.notes
        revision = workspace.merge(proposed, workspace.version_files(proposed), check_version)
        if preflight(revision=revision) != tap:
            raise ValueError("Tap main changed during version preparation")
        number = dispatch(SOURCE, "release-candidate.yml", {
            "ref": revision, "signed_packages": True, "publish_image": True,
            "codex_release": FIRST_CODEX if proposed.version == "0.1.0" else "latest",
            "release_notes": proposed.notes})
    attempt = wait(SOURCE, "release-candidate.yml", number, revision, 150)
    if not attempt:
        raise ValueError("Candidate timed out. Resume by its exact run ID once successful.")
    download(number, attempt, directory)
    checksum = hashlib.sha256((directory / "SHA256SUMS").read_bytes()).hexdigest()
    metadata = json.loads((directory / "release.json").read_bytes())
    version = metadata["version"]
    codex = metadata.get("codexRelease", "")
    notes = check_notes((directory / "release-notes.md").read_bytes().decode(), version)
    if (not re.fullmatch(r"tags/rust-v[0-9]+\.[0-9]+\.[0-9]+", codex)
            or version == "0.1.0" and codex != FIRST_CODEX
            or version != expected_version or (expected_notes is not None and notes != expected_notes)
            or metadata["candidateAttempt"] != attempt or preflight(revision=revision) != tap):
        raise ValueError("Candidate inputs, attempt or main revisions changed")
    frozen = dict(candidate=number, attempt=attempt, revision=revision, checksum=checksum,
                  version=version, tap=tap, base=base)
    result = public.publish_release(arguments(frozen, directory), prepare=True)
    frozen["release"] = result["releaseId"]
    output("frozen", frozen)
    details = json.dumps(frozen | {"codex": codex, "images": metadata["images"]}, indent=2)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as stream:
        print(f"### Review v{version} ({result['status']})\n"
              f"[Review draft and assets]({URL}/releases) · "
              f"[Candidate {number}, attempt {attempt}](https://github.com/{SOURCE}/actions/runs/{number})\n\n"
              "Approval exposes the prerelease, starts Homebrew and authorizes stable promotion "
              "only after verification. Candidate images may already be visible.\n\n"
              + "    " + details.replace("\n", "\n    "), file=stream)


def start_tap(frozen, directory):
    if (not os.environ.get("HOMEBREW_TAP_TOKEN")
            or preflight(approved=True, revision=frozen["revision"]) != frozen["tap"]):
        raise ValueError("Missing tap access or changed tap main")
    download(frozen["candidate"], frozen["attempt"], directory)
    args = arguments(frozen, directory)
    args.execute = True
    public.publish_release(args, approved_release=frozen["release"])
    return dispatch(TAP, "publish.yml", {
        "source_revision": frozen["revision"], "version": frozen["version"],
        "checksums_sha256": frozen["checksum"], "tap_revision": frozen["tap"]})


def finish(frozen, directory, number):
    attempt = wait(TAP, "publish.yml", number, frozen["tap"], 45)
    if not attempt:
        raise ValueError("Homebrew timed out. Inspect the linked run before resuming.")
    receipt = directory.parent / "receipt"
    publish.command("gh", "run", "download", str(number), "--repo", TAP, "--name",
                    f"verified-tap-{number}-{attempt}", "--dir", str(receipt),
                    env=dict(os.environ, GH_TOKEN=os.environ["HOMEBREW_TAP_TOKEN"]))
    tested = json.loads((receipt / "verified.json").read_bytes())
    if tested["checksum"] != frozen["checksum"] or tested["revision"] != frozen["revision"]:
        raise ValueError("Homebrew tested a different candidate")
    args = arguments(frozen, directory)
    args.stage_only = False
    args.tap_head, args.tap_run = tested["head"], run_id(tested["run"])
    public.publish_release(args, approved_release=frozen["release"])
    preflight(approved=True, revision=frozen["revision"])
    args.execute = True
    result = public.publish_release(args, approved_release=frozen["release"])
    latest = publish.api(f"repos/{SOURCE}/releases/latest")
    if (latest["id"] != frozen["release"] or latest["tag_name"] != "v" + frozen["version"]
            or latest["draft"] or latest["prerelease"]):
        raise ValueError("GitHub did not confirm this release as stable and latest")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as stream:
        print(json.dumps(result, sort_keys=True), file=stream)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=("prepare", "publish", "finish"))
    phase = parser.parse_args().phase
    directory = Path(os.environ["RUNNER_TEMP"]) / "release"
    if phase == "prepare":
        prepare(directory, os.environ.get("RESUME", ""))
        return
    frozen = json.loads(os.environ["FROZEN"])
    if frozen["base"] != os.environ["GITHUB_SHA"]:
        raise ValueError("Unrecognized source revision")
    if phase == "publish":
        number = start_tap(frozen, directory)
        output("tap_run", number)
        # Refresh the one-hour App token before the final read-only checks.
        wait(TAP, "publish.yml", number, frozen["tap"], 35)
    else:
        finish(frozen, directory, run_id(os.environ["TAP_RUN"]))


if __name__ == "__main__":
    main()
