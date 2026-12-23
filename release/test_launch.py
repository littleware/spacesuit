"""Exercise the complete release ordering with local packages and simulated remote services."""
import base64
from argparse import Namespace
from contextlib import chdir, ExitStack, redirect_stdout
from copy import deepcopy
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import drive
import launch
import prepare
import public
import publish
import stage
from test_public import bundle, freeze, REVISION, HEAD, IMAGES
from test_stage import GithubFixture


class Release(unittest.TestCase):
    def setUp(self):
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        root = Path(self.stack.enter_context(tempfile.TemporaryDirectory()))
        self.stack.enter_context(chdir(root))
        self.stack.enter_context(redirect_stdout(io.StringIO()))
        self.files = {
            "Cargo.toml": '[workspace]\nmembers = ["cli"]\n[workspace.package]\nversion = "0.1.0"\n',
            "Cargo.lock": 'version = 4\n[[package]]\nname = "spacesuit-cli"\nversion = "0.1.0"\n',
            "cli/Cargo.toml": '[package]\nname = "spacesuit-cli"\nversion.workspace = true\n',
            "README.md": ("Spacesuit provides an isolated workspace.\n\n## What Spacesuit does\n\n"
                          "- **Work together.** Share a project with a second agent."),
        }
        with patch.object(prepare, "git", return_value=self.files["README.md"]):
            self.notes = prepare.first_release(REVISION, "0.1.0", "")
        self.directory = root / "assets"
        self.directory.mkdir()
        metadata = bundle(self.directory) | {"codexRelease": "tags/rust-v0.179.0"}
        (self.directory / "release-notes.md").write_bytes(self.notes.encode("utf-8"))
        (self.directory / "release.json").write_text(json.dumps(metadata))
        self.checksum = freeze(self.directory)
        self.stack.enter_context(patch.dict(os.environ, {
            "GITHUB_REF": "refs/heads/main", "GITHUB_SHA": REVISION, "GITHUB_REPOSITORY": launch.SOURCE,
            "GITHUB_RUN_ID": "72", "GITHUB_RUN_ATTEMPT": "1", "GITHUB_EVENT_NAME": "workflow_dispatch",
            "GITHUB_OUTPUT": str(root / "output"), "GITHUB_STEP_SUMMARY": str(root / "summary"),
            "HOMEBREW_TAP_TOKEN": "fixture", "EXPECTED_BASE": "", "RELEASE_VERSION": "auto", "RELEASE_BODY": ""}))
        self.github = GithubFixture()
        self.github.commit = REVISION
        self.github.release = None
        self.writes = []
        self.tags = []
        self.main = REVISION
        self.review = []
        self.tap = HEAD
        self.public_repos = True
        self.reviewers = ["owner"]
        self.signing_rules = []
        self.attempt = 2
        self.tap_result = "success"
        self.receipt = dict(head="d" * 40, run=77, checksum=self.checksum, revision=REVISION)
        self.payload = (self.directory / "collaboration.bundle.json").read_bytes()
        self.stack.enter_context(patch.object(publish, "api", side_effect=self.api))
        self.stack.enter_context(patch.object(stage, "api", side_effect=self.metadata))
        self.stack.enter_context(patch.object(stage, "gh", side_effect=self.github.gh))
        self.stack.enter_context(patch.object(publish, "command", side_effect=self.command))
        self.stack.enter_context(patch.object(publish, "image_state", return_value=[]))
        self.stack.enter_context(patch.object(public, "promote_images", side_effect=lambda *a: self.writes.append("images")))
        for name in ("verify_provenance", "verify_images", "verify_anonymous_images", "verify_anonymous_assets"):
            self.stack.enter_context(patch.object(public, name))
        self.publication = self.stack.enter_context(patch.object(public, "publish_release", wraps=public.publish_release))

    def command(self, *args, **kwargs):
        if args[0] == "git":
            if args[1] == "rev-parse":
                return REVISION.encode()
            if args[1] == "status":
                return b""
            self.assertEqual(args[1], "show")
            self.assertTrue(args[2].startswith(os.environ["GITHUB_SHA"] + ":"))
            return self.files[args[2].split(":")[1]].encode()
        if args[:3] == ("gh", "run", "download"):
            if args[3] == "42":
                self.assertIn("spacesuit-release-42-2", args)
            else:
                self.assertIn("verified-tap-55-1", args)
                receipt = Path(args[-1])
                receipt.mkdir(exist_ok=True)
                (receipt / "verified.json").write_text(json.dumps(self.receipt))
        elif "inspect" in args:
            return next(IMAGES[key].encode() for key, name in publish.COMPONENTS.items()
                        if args[4].endswith("/" + name + ":latest"))
        else:
            self.assertIn("create", args)

    def metadata(self, endpoint, paginate=False):
        if "/releases?" in endpoint and not self.github.release:
            return self.github.extra_releases
        if "/git/ref/" in endpoint:
            self.assertTrue(self.tags, "Draft preparation must work without a version tag")
        return self.github.api(endpoint, paginate)

    def api(self, endpoint, *, method=None, body=None, tap=False, **kwargs):
        repo = launch.TAP if tap or endpoint == "repos/" + launch.TAP else launch.SOURCE
        path = endpoint.removeprefix("repos/" + repo).lstrip("/")
        if method:
            if path.endswith("/dispatches"):
                self.assertEqual(body["ref"], "main")
                if tap:
                    self.assertEqual(body["inputs"]["checksums_sha256"], self.checksum)
                    self.assertEqual(path, "actions/workflows/publish.yml/dispatches")
                    self.writes.append("tap")
                    return {"workflow_run_id": 55}
                if path == "actions/workflows/public-release.yml/dispatches":
                    self.controller = body["inputs"]
                    self.writes.append("controller")
                    return {"workflow_run_id": 72}
                self.assertEqual(body["inputs"], dict(ref=REVISION, signed_packages=True,
                                 publish_image=True, codex_release="tags/rust-v0.179.0",
                                 release_notes=self.notes))
                self.writes.append("build")
                return {"workflow_run_id": 42}
            if path == "releases":
                self.writes.append("draft")
                self.github.release = body | {"id": 17}
                return deepcopy(self.github.release)
            if path == "git/refs":
                self.tags.append(body)
                self.writes.append("tag")
                return
            self.assertEqual(path, "releases/17")
            self.github.release.update(body)
            self.writes.append("prerelease" if body["prerelease"] else "stable")
            return
        if not path:
            return dict(private=not self.public_repos, visibility="public", owner=dict(type="Organization"))
        if path == "commits/main":
            return {"sha": self.tap if tap else self.main}
        if path.startswith("actions/workflows/public-release.yml/runs?"):
            return {"workflow_runs": []}
        if path == "releases/latest":
            return self.github.release
        if path == "environments/release-signing":
            return dict(protection_rules=self.signing_rules)
        if path == "environments/release-publication":
            return dict(id=7, protection_rules=[dict(type="required_reviewers", reviewers=self.reviewers)])
        if path == "actions/runs/72/approvals":
            return self.review
        if path.startswith("git/ref/tags/"):
            return next((tag for tag in self.tags if tag["ref"] == "refs/" + path.removeprefix("git/ref/")), None)
        if "/jobs?" in path:
            names = publish.MAC_JOBS if tap else ["Signed Windows package", "Signed macOS (macos-15)",
                "Signed macOS (macos-15-intel)", "Assemble and scan every candidate platform",
                "Freeze signed release bundle"]
            return {"jobs": [dict(name=name, conclusion=self.tap_result if tap else "success") for name in names]}
        if path.startswith("contents/"):
            formula = f'revision: "{REVISION}"\nversion "0.1.0"\narm64_sequoia: "{"a"*64}"\nsequoia: "{"b"*64}"'
            binding = hashlib.sha256(REVISION.encode() + b"\0" + self.payload).hexdigest()
            formula += (f'\nurl "https://github.com/{launch.SOURCE}/releases/download/v0.1.0/collaboration.bundle.json"\n'
                        f'    sha256 "{hashlib.sha256(self.payload).hexdigest()}"\n'
                        f'ENV["SPACESUIT_COLLABORATION_BINDING"] = "{binding}"')
            return {"sha": "workflow", "content": base64.b64encode(formula.encode()).decode()}
        workflow, revision = {"actions/runs/42": ("release-candidate", REVISION),
                              "actions/runs/55": ("publish", HEAD),
                              "actions/runs/77": ("tests", "d" * 40)}[path]
        return dict(head_sha=revision, head_branch="main", path=f".github/workflows/{workflow}.yml",
                    event="workflow_dispatch", status="completed", conclusion="success",
                    display_title="Homebrew public", run_attempt=1 if tap else self.attempt)

    def draft(self, resume=""):
        launch.prepare(self.directory, resume)
        return json.loads(Path("output").read_text().splitlines()[-1].removeprefix("frozen="))

    def approve(self, decision="approved", identifier=7):
        self.review = [dict(state=decision, environments=[dict(id=identifier, name=launch.ENVIRONMENT)])]

    def test_one_approval_then_prerelease_tap_dry_run_and_stable(self):
        frozen = self.draft()
        self.assertEqual(self.writes, ["build", "draft"])
        self.assertEqual(set(self.github.uploaded), {p.name for p in self.directory.iterdir()})
        self.assertTrue(self.github.release["draft"])
        self.assertEqual(self.github.release["body"], self.notes)
        self.approve()
        number = launch.start_tap(frozen, self.directory)
        self.assertEqual(self.writes[-3:], ["tag", "prerelease", "tap"])
        self.assertEqual(self.tags, [{"ref": "refs/tags/v0.1.0", "sha": REVISION}])
        self.tap = "e" * 40  # The tested formula was squash-merged.
        launch.finish(frozen, self.directory, number)
        self.assertEqual(self.writes[-2:], ["images", "stable"])
        self.assertEqual(self.github.release["make_latest"], "true")
        self.assertEqual(self.publication.call_count, 4)

    def test_agent_preview_start_and_single_approval_delivery(self):
        body = "Spacesuit runs project tools.\n\n### Why Spacesuit?\n\n- Work in a separate environment."
        args = Namespace(command="preview", base=REVISION, notes_stdin=True, version="auto")
        with patch("sys.stdin", io.StringIO(body)), redirect_stdout(io.StringIO()) as preview:
            drive.drive(args)
        self.notes = preview.getvalue().split("\n", 1)[1].rstrip()
        self.assertIn(body, self.notes)
        self.assertIn("### Install on macOS", self.notes)
        self.assertIn("### Install on Windows", self.notes)
        self.assertIn("### Your first project", self.notes)
        self.assertEqual(self.writes, [])
        args.command = "start"
        with patch("sys.stdin", io.StringIO(body)):
            self.assertEqual(drive.drive(args), 72)
        self.assertEqual(self.controller, {"version": "0.1.0", "notes": body, "expected_base": REVISION})
        os.environ.update(RELEASE_BODY=body, RELEASE_VERSION="0.1.0", EXPECTED_BASE=REVISION)
        (self.directory / "release-notes.md").write_bytes(self.notes.encode("utf-8"))
        self.checksum = self.receipt["checksum"] = freeze(self.directory)
        frozen = self.draft()
        self.assertEqual(self.github.release["body"], self.notes)
        self.assertEqual(self.writes, ["controller", "build", "draft"])
        self.approve()
        number = launch.start_tap(frozen, self.directory)
        launch.finish(frozen, self.directory, number)
        self.assertEqual(self.writes, ["controller", "build", "draft", "tag", "prerelease", "tap", "images", "stable"])

    def test_update_preview_and_workflow_use_the_same_notes(self):
        self.github.extra_releases.append(dict(tag_name="v0.0.9", draft=False, prerelease=False))
        body = "### New Features\n\n- Reopen the last workspace from your project list."
        args = Namespace(command="preview", base=REVISION, notes_stdin=True, version="auto")
        with patch.object(prepare, "changes_since", return_value=[("New Features", "Add workspace history")]):
            with patch("sys.stdin", io.StringIO(body)), redirect_stdout(io.StringIO()) as preview:
                drive.drive(args)
            self.notes = preview.getvalue().split("\n", 1)[1].rstrip()
            self.assertIn("What's Changed (v0.0.9 to v0.1.0)", self.notes)
            self.assertIn(body, self.notes)
            self.assertIn(f"compare/v0.0.9...{REVISION}", self.notes)
            self.assertNotIn("### Your first project", self.notes)
            self.assertEqual(self.writes, [])
            os.environ.update(RELEASE_BODY=body, EXPECTED_BASE=REVISION)
            (self.directory / "release-notes.md").write_bytes(self.notes.encode("utf-8"))
            self.checksum = freeze(self.directory)
            self.draft()
        self.assertEqual(self.github.release["body"], self.notes)
        self.assertEqual(self.writes, ["build", "draft"])

    def test_agent_refuses_an_active_hold_or_stale_preview(self):
        self.public_repos = False
        args = Namespace(command="start", base=REVISION, notes_stdin=False, version="auto")
        with self.assertRaisesRegex(ValueError, "public"):
            drive.drive(args)
        self.public_repos = True
        os.environ["EXPECTED_BASE"] = HEAD
        with self.assertRaisesRegex(ValueError, "source changed"):
            self.draft()
        self.assertEqual(self.writes, [])

    def test_existing_release_and_tag_stop_new_candidate(self):
        self.draft()
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.draft()
        self.assertEqual(self.writes, ["build", "draft"])

    def test_version_change_builds_and_publishes_only_the_verified_merge(self):
        os.environ.update(GITHUB_SHA="e" * 40, RELEASE_VERSION="0.1.0")
        self.main = os.environ["GITHUB_SHA"]
        for path in ("Cargo.toml", "Cargo.lock"):
            self.files[path] = self.files[path].replace("0.1.0", "0.0.9")
        self.notes = self.notes.replace(REVISION, self.main)
        (self.directory / "release-notes.md").write_bytes(self.notes.encode("utf-8"))
        self.checksum = self.receipt["checksum"] = freeze(self.directory)

        def merge(proposal, changes, check):
            self.assertEqual(proposal.base, self.main)
            self.assertEqual(set(changes), {"Cargo.toml", "Cargo.lock"})
            self.assertTrue(all('version = "0.1.0"' in data for data in changes.values()))
            self.main = REVISION
            return self.main

        with patch.object(launch.workspace, "merge", side_effect=merge):
            frozen = self.draft()
        self.assertEqual(frozen["base"], os.environ["GITHUB_SHA"])
        self.assertEqual(frozen["revision"], REVISION)
        self.assertEqual(self.github.release["target_commitish"], REVISION)
        self.approve()
        number = launch.start_tap(frozen, self.directory)
        launch.finish(frozen, self.directory, number)
        self.assertEqual(self.tags, [{"ref": "refs/tags/v0.1.0", "sha": REVISION}])
        self.assertEqual(self.writes[-1], "stable")

    def test_next_release_selects_strict_candidate_inputs(self):
        os.environ["RELEASE_VERSION"] = "patch"
        with patch.object(launch.workspace, "merge", return_value=REVISION), \
                patch.object(launch, "dispatch", return_value=42) as dispatch, \
                patch.object(launch, "wait", return_value=None), self.assertRaisesRegex(ValueError, "timed out"):
            self.draft()
        inputs = dispatch.call_args.args[2]
        self.assertEqual(inputs["codex_release"], "latest")
        self.assertIn("v0.1.1", inputs["release_notes"])
        self.assertEqual(self.writes, [])

    def test_newer_stable_release_cannot_be_rolled_back(self):
        frozen = self.draft()
        self.approve()
        self.github.extra_releases.append({"tag_name": "v0.2.0", "draft": False, "prerelease": False})
        with self.assertRaisesRegex(ValueError, "newer version"):
            launch.start_tap(frozen, self.directory)
        self.assertEqual(self.writes, ["build", "draft"])

    def test_no_approval_or_lost_approval_cannot_promote(self):
        frozen = self.draft()
        with self.assertRaisesRegex(ValueError, "approval"):
            launch.start_tap(frozen, self.directory)
        self.approve()
        number = launch.start_tap(frozen, self.directory)
        self.review.clear()
        with self.assertRaisesRegex(ValueError, "approval"):
            launch.finish(frozen, self.directory, number)
        self.assertEqual(self.writes, ["build", "draft", "tag", "prerelease", "tap"])

    def test_anonymous_download_failure_prevents_stable_aliases(self):
        frozen = self.draft()
        self.approve()
        number = launch.start_tap(frozen, self.directory)
        with patch.object(public, "verify_anonymous_assets", side_effect=ValueError("download unavailable")):
            with self.assertRaisesRegex(ValueError, "download unavailable"):
                launch.finish(frozen, self.directory, number)
        self.assertEqual(self.writes[-1], "tap")
        self.assertTrue(self.github.release["prerelease"])

    def test_resume_uses_original_metadata_and_rejects_new_text(self):
        self.draft()
        with patch.object(stage, "gh", return_value=(self.directory / "release.json").read_bytes()):
            self.assertEqual(drive.drive(Namespace(command="resume", candidate=None, base=None)), 72)
        self.assertEqual(self.controller, {"expected_base": REVISION, "resume_candidate": "42"})
        os.environ["RELEASE_BODY"] = "New notes"
        with self.assertRaisesRegex(ValueError, "reuse"):
            self.draft("42")
        self.assertEqual(self.writes, ["build", "draft", "controller"])

    def test_monitor_reports_frozen_inputs_without_approving(self):
        self.draft()
        with patch.object(stage, "gh", return_value=(self.directory / "release.json").read_bytes()), \
                patch.object(drive, "status", return_value="waiting"), redirect_stdout(io.StringIO()) as stream:
            drive.follow(72, watch=False)
        for expected in (self.checksum, REVISION, "0.1.0", "0.179.0", "release-publication"):
            self.assertIn(expected, stream.getvalue())
        self.assertEqual(self.writes, ["build", "draft"])
        self.assertFalse(self.review)

    def test_replaced_candidate_notes_and_edited_draft_prevent_delivery(self):
        path = self.directory / "release-notes.md"
        path.write_bytes(self.notes.replace("workspace", "environment").encode("utf-8"))
        freeze(self.directory)
        with self.assertRaisesRegex(ValueError, "Candidate inputs"):
            self.draft()
        self.assertEqual(self.writes, ["build"])
        path.write_bytes(self.notes.encode("utf-8"))
        freeze(self.directory)
        frozen = self.draft("42")
        self.approve()
        self.github.release["body"] += " edited"
        with self.assertRaisesRegex(ValueError, "metadata differs"):
            launch.start_tap(frozen, self.directory)
        self.assertEqual(self.writes, ["build", "draft"])

    def test_private_unprotected_and_rerun_never_dispatch(self):
        self.public_repos = False
        with self.assertRaisesRegex(ValueError, "public"):
            self.draft()
        self.public_repos = True
        self.signing_rules = [{"type": "required_reviewers"}]
        with self.assertRaisesRegex(ValueError, "additional review"):
            self.draft()
        self.signing_rules = []
        self.reviewers = []
        with self.assertRaisesRegex(ValueError, "reviewer"):
            self.draft()
        os.environ["GITHUB_RUN_ATTEMPT"] = "2"
        with self.assertRaisesRegex(ValueError, "fresh"):
            self.draft()
        self.assertEqual(self.writes, [])

    def test_draft_retry_reuses_identical_bytes_and_requires_fresh_approval(self):
        self.github.fail_name = "release.json"
        with self.assertRaisesRegex(ValueError, "interrupted"):
            self.draft()
        self.github.fail_name = None
        frozen = self.draft("42")
        self.assertEqual(len(set(self.github.uploaded)), len(self.github.uploaded))
        for state, identifier in (("rejected", 7), ("approved", 8)):
            self.approve(state, identifier)
            with self.assertRaisesRegex(ValueError, "approval"):
                launch.start_tap(frozen, self.directory)
        self.assertEqual(self.writes, ["build", "draft"])

    def test_attempt_tap_and_replaced_draft_block_before_tag(self):
        frozen = self.draft()
        self.approve()
        self.tap = "f" * 40
        with self.assertRaisesRegex(ValueError, "tap main"):
            launch.start_tap(frozen, self.directory)
        self.tap = HEAD
        self.attempt += 1
        with self.assertRaisesRegex(ValueError, "attempt"):
            launch.start_tap(frozen, self.directory)
        self.attempt -= 1
        self.github.release["id"] += 1
        with self.assertRaisesRegex(ValueError, "replaced"):
            launch.start_tap(frozen, self.directory)
        self.assertEqual(self.writes, ["build", "draft"])

    def test_tap_failure_and_wrong_receipt_leave_only_prerelease(self):
        frozen = self.draft()
        self.approve()
        number = launch.start_tap(frozen, self.directory)
        self.tap_result = "skipped"
        with self.assertRaisesRegex(ValueError, "Both native"):
            launch.finish(frozen, self.directory, number)
        self.tap_result = "success"
        self.payload += b"changed"
        with self.assertRaisesRegex(ValueError, "Homebrew payload"):
            launch.finish(frozen, self.directory, number)
        self.receipt["checksum"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "different candidate"):
            launch.finish(frozen, self.directory, number)
        self.assertEqual(self.writes, ["build", "draft", "tag", "prerelease", "tap"])
        self.assertTrue(self.github.release["prerelease"])

    def test_retry_after_public_prerelease_does_not_retag_or_rebuild(self):
        frozen = self.draft()
        self.approve()
        launch.start_tap(frozen, self.directory)
        self.assertEqual(self.draft("42"), frozen)
        self.assertEqual(self.writes, ["build", "draft", "tag", "prerelease", "tap"])

    def test_withdrawn_prerelease_stops_final_promotion(self):
        frozen = self.draft()
        self.approve()
        number = launch.start_tap(frozen, self.directory)
        self.github.release["draft"] = True
        with self.assertRaisesRegex(ValueError, "verified public prerelease"):
            launch.finish(frozen, self.directory, number)
        self.assertEqual(self.writes[-1], "tap")

    def test_wait_checks_exact_workflow_and_revision_before_continuing(self):
        for name, sha in (("publish.yml", REVISION), ("release-candidate.yml", HEAD)):
            with self.assertRaisesRegex(ValueError, "Unexpected workflow"):
                launch.wait(launch.SOURCE, name, 42, sha, 1)

    def test_different_codex_input_does_not_prepare_draft(self):
        path = self.directory / "release.json"
        path.write_text(json.dumps(json.loads(path.read_text()) | {"codexRelease": "latest"}))
        freeze(self.directory)
        with self.assertRaisesRegex(ValueError, "Candidate inputs"):
            self.draft("42")
        self.assertEqual(self.writes, [])


if __name__ == "__main__":
    unittest.main()
