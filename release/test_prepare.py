"""TC-SEC-PLATFORM-009: release planning, version PRs and recovery."""
import base64
from contextlib import chdir, redirect_stdout
import io
from pathlib import Path
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import drive
import launch
import prepare
from prepare import git
import publish
import stage
import version
from test_check_local_upgrade import isolated_git


class Preparation(unittest.TestCase):
    def setUp(self):
        self.enterContext(chdir(self.enterContext(tempfile.TemporaryDirectory())))
        self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(isolated_git())
        git("init", "-q", "-b", "main")
        git("config", "user.email", "test@example.test")
        git("config", "user.name", "Test")
        git("config", "commit.gpgSign", "false")
        Path("Cargo.toml").write_bytes(b'[workspace]\nmembers = ["cli"]\n[workspace.package]\nversion = "0.1.0"\n')
        Path("cli").mkdir()
        Path("cli/Cargo.toml").write_bytes(b'[package]\nname = "spacesuit-cli"\nversion.workspace = true\n')
        Path("Cargo.lock").write_bytes(b'version = 4\n[[package]]\nname = "spacesuit-cli"\nversion = "0.1.0"\n'
                                       b'[[package]]\nname = "example"\nversion = "0.1.0"\nsource = "registry"\n')
        Path("README.md").write_bytes(
            b"<h1>Work together.</h1>\n\nSpacesuit helps you [get started](docs/setup.md).\n\n"
            b"## What Spacesuit does\n\n- **Compare ideas.** Test two changes in separate workspaces.\n"
            b"  More detail belongs in the guide.\n\n## Other content\n\n- **Details.** More information.")
        self.base = self.commit("First project setup")
        self.releases = []
        self.enterContext(patch.object(stage, "api", side_effect=self.metadata))
        self.api = self.enterContext(patch.object(publish, "api", return_value=None))

    def commit(self, title):
        git("add", ".")
        git("commit", "-q", "--allow-empty", "-m", title)
        return git("rev-parse", "HEAD").strip()

    def metadata(self, endpoint, paginate=False):
        if "/git/ref/" in endpoint:
            return {"ref": "refs/tags/v0.1.0", "object": {"type": "commit", "sha": self.base}}
        self.assertTrue(paginate and "/releases?" in endpoint)
        return self.releases

    def previous(self):
        git("tag", "-a", "-m", "First stable", "v0.1.0", self.base)
        self.releases.extend([dict(tag_name="v0.1.0", draft=False, prerelease=False),
                              dict(tag_name="v8.0.0", draft=True, prerelease=True),
                              dict(tag_name="v9.0.0", draft=False, prerelease=True)])

    def test_first_release_uses_current_docs_and_never_writes(self):
        self.releases.extend([dict(tag_name="v8.0.0", draft=True, prerelease=False),
                              dict(tag_name="v9.0.0", draft=False, prerelease=True)])
        proposal = prepare.plan(self.base)
        self.assertEqual(proposal.version, "0.1.0")
        self.assertEqual(version.version_files(proposal), {})
        self.assertTrue(proposal.notes.startswith("## Spacesuit v0.1.0\n\n**Work together.**"))
        self.assertIn(f"blob/{self.base}/docs/setup.md", proposal.notes)
        self.assertIn("### Why Spacesuit?\n\n- **Compare ideas.** Test two changes in separate workspaces.", proposal.notes)
        self.assertNotIn("More detail", proposal.notes)
        self.assertNotIn("Other content", proposal.notes)
        self.assertNotIn("Full changelog", proposal.notes)
        self.assertFalse(any(c.kwargs.get("method") for c in self.api.call_args_list))
        self.assertEqual(git("status", "--porcelain"), "")

    def test_first_release_generated_and_edited_guides_match(self):
        body = "Spacesuit runs your project tools.\n\n### Why Spacesuit?\n\n- Keep changes separate."
        generated = prepare.plan(self.base, "2.3.4").notes
        edited = prepare.plan(self.base, "2.3.4", body).notes
        self.assertIn(body, edited)
        self.assertEqual(generated.split("### Supported platforms")[1], edited.split("### Supported platforms")[1])
        platforms = edited.split("### Supported platforms")[1].split("### Install on macOS")[0]
        self.assertIn("Local runtime", platforms)
        self.assertIn("For local Docker, keep your computer on and connected", platforms)
        self.assertIn(f"[Kubernetes cluster]({prepare.URL}/blob/{self.base}/docs/concepts/kubernetes.md)", platforms)
        self.assertIn("Linux ARM64 or AMD64", platforms)
        self.assertIn("while your computer is off", platforms)
        for item in ("macOS on Apple Silicon", "macOS on Intel", "Windows 10 x64", "OrbStack", "Docker Desktop",
                     "spacesuit-2.3.4-macos-arm64.dmg", "spacesuit-2.3.4-macos-x86_64.dmg",
                     "spacesuit-2.3.4-windows-x86_64.zip", "brew tap spacesuitdev/spacesuit",
                     "brew install spacesuitdev/spacesuit/spacesuit", "./spacesuit-setup install",
                     "Application Support/Spacesuit/bin", "Open a terminal in the extracted folder",
                     ".\\spacesuit-setup.exe install", "updated user `PATH`",
                     "```sh\nspacesuit init\nspacesuit policy\n```", "spacesuit launch --connect",
                     "host container engine", ".devcontainer/spacesuit.yaml"):
            self.assertIn(item, edited)
        for guide in ("macos", "windows", "first-project"):
            self.assertIn(f"blob/{self.base}/docs/getting-started/{guide}.md", edited)
        self.assertNotIn("spacesuit-0.1.0-", edited)
        with self.assertRaises(ValueError):
            prepare.plan(self.base, body=body + "\n\n### Install on macOS\n\nUse another package.")

    def test_patch_contains_only_the_fix_and_the_reviewed_comparison(self):
        self.previous()
        head = self.commit("fix: Keep the selected branch (#34)")
        proposal = prepare.plan(head)
        self.assertEqual(proposal.notes, "## What's Changed (v0.1.0 to v0.1.1)\n\n"
                         "### Fixes\n\n- Keep the selected branch (#34)\n\n"
                         f"[Full changelog]({prepare.URL}/compare/v0.1.0...{head})")
        for bad_link in ("compare/v0.0.1", "compare/main"):
            with self.assertRaisesRegex(ValueError, "changelog"):
                prepare.check_notes(proposal.notes.replace("compare/v0.1.0", bad_link), proposal.version)

    def test_exact_range_grouping_and_automatic_versions(self):
        self.previous()
        with self.assertRaisesRegex(ValueError, "No changes"):
            prepare.plan(self.base)
        fix = self.commit("fix(cli): Keep the selected project (#12)")
        self.assertEqual(prepare.plan(fix).version, "0.1.1")
        feature = self.commit("feat: Add a project switcher (#13)")
        proposal = prepare.plan(feature)
        self.assertEqual(proposal.version, "0.2.0")
        self.assertIn("### New Features\n\n- Add a project switcher (#13)", proposal.notes)
        self.assertIn("### Fixes\n\n- Keep the selected project (#12)", proposal.notes)
        self.assertNotIn("First project setup", proposal.notes)
        self.assertIn(f"compare/v0.1.0...{feature}", proposal.notes)
        breaking = self.commit("feat(cli)!: Rename the project switch")
        proposal = prepare.plan(breaking)
        self.assertEqual(proposal.version, "1.0.0")
        self.assertIn("### Breaking Changes\n\n- Rename the project switch", proposal.notes)
        self.assertIn("### Migration Notes", proposal.notes)
        self.assertIn(f"blob/{breaking}/docs/operations/update-and-rollback.md", proposal.notes)

    def test_update_sections_use_the_range_and_require_migration_steps(self):
        self.previous()
        self.commit("Improve project setup")
        self.commit("feat: Add a workspace picker")
        self.commit("fix: Restore the selected project")
        self.commit("feat!: Rename the workspace option")
        head = self.commit("migration: Use the new workspace option")
        notes = prepare.plan(head).notes
        self.assertEqual([line for line in notes.splitlines() if line.startswith("### ")],
                         ["### Highlights", "### New Features", "### Fixes",
                          "### Breaking Changes", "### Migration Notes"])
        self.assertIn("### Migration Notes\n\n- Use the new workspace option", notes)
        self.assertNotIn("brew install", notes)
        breaking = "### Breaking Changes\n\n- The workspace flag changed."
        edited = breaking + "\n\n### Migration Notes\n\n- Change the flag in your scripts."
        self.assertIn(edited, prepare.plan(head, body=edited).notes)
        for text in ("### Highlights\n\n- Faster setup.", breaking, edited + "\n\n" + breaking):
            with self.subTest(text=text), self.assertRaises(ValueError):
                prepare.plan(head, body=text)

    def test_explicit_versions_and_lock_integrity(self):
        self.previous()
        base = self.commit("Add a project switcher (#13)")
        for request, expected in [("patch", "0.1.1"), ("minor", "0.2.0"), ("major", "1.0.0"),
                                  ("v2.3.4", "2.3.4"), ("1.0.1", "1.0.1")]:
            with self.subTest(request=request):
                proposal = prepare.plan(base, request)
                files = version.version_files(proposal)
                self.assertEqual(set(files), {"Cargo.toml", "Cargo.lock"})
                self.assertEqual(tomllib.loads(files["Cargo.toml"])["workspace"]["package"]["version"], expected)
                self.assertEqual([p["version"] for p in tomllib.loads(files["Cargo.lock"])["package"]],
                                 [expected, "0.1.0"])
        self.assertEqual(git("status", "--porcelain"), "")
        for invalid in ("0.1.0", "0.0.9", "0.2.0-rc", "000.01.01", "2", "HEAD", "v1.2.3\n"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                prepare.plan(base, invalid)

    def test_breaking_footer_affects_version_without_copying_private_context(self):
        self.previous()
        fix = self.commit("fix: Add the missing project label (#35)")
        self.assertEqual(prepare.plan(fix).version, "0.1.1")
        head = self.commit("Change the project setting (#36)\n\nBREAKING CHANGE: internal context")
        proposed = prepare.plan(head)
        self.assertEqual(proposed.version, "1.0.0")
        self.assertIn("### Migration Notes", proposed.notes)
        self.assertNotIn("internal context", proposed.notes)

    def test_prepared_version_is_reused_and_bad_locks_fail(self):
        self.previous()
        base = self.commit("Fix project selection")
        for path, data in version.version_files(prepare.plan(base)).items():
            Path(path).write_bytes(data.encode("utf-8"))
        tip = self.commit("Prepare Spacesuit v0.1.1 (#15)")
        ready = prepare.plan(tip)
        self.assertEqual(ready.version, "0.1.1")
        self.assertNotIn("#15", ready.notes)
        self.assertEqual(version.version_files(ready), {})
        Path("Cargo.lock").write_bytes(Path("Cargo.lock").read_bytes().replace(b"0.1.1", b"0.2.0"))
        with self.assertRaisesRegex(ValueError, "identities"):
            version.version_files(prepare.plan(self.commit("Edit lock")))

    def test_existing_draft_or_tag_is_never_replaced(self):
        self.releases.append(dict(tag_name="v0.1.0", draft=True, prerelease=True))
        with self.assertRaisesRegex(ValueError, "Resume"):
            prepare.plan(self.base)
        self.releases.clear()
        self.api.return_value = {"ref": "refs/tags/v0.1.0"}
        with self.assertRaisesRegex(ValueError, "tag"):
            prepare.plan(self.base)

    def test_moved_previous_tag_fails(self):
        self.previous()
        head = self.commit("Fix project startup")
        git("tag", "-f", "v0.1.0", head)
        with self.assertRaisesRegex(ValueError, "frozen source"):
            prepare.plan(head)

    def test_public_text_and_heading_boundaries(self):
        content = "Spacesuit runs project tools.\n\n### Why Spacesuit?\n\n- Choose your workspace."
        proposal = prepare.plan(self.base, body=content)
        self.assertIn(content, proposal.notes)
        for text in ("\u2014", "&mdash;", "&#8212;", "&#x2014;", "<html>", "\x00", "a" * 25000):
            with self.subTest(text=text[:8]), self.assertRaises(ValueError):
                prepare.plan(self.base, body=content + text)
        with self.assertRaises(ValueError):
            prepare.check_notes(proposal.notes, "1.0.0")
        with self.assertRaises(ValueError):
            prepare.plan(self.base, body="### Highlights\n\n")
        with self.assertRaises(ValueError):
            prepare.plan(self.base, body=content + "\n\n### Fixes")

    def test_verified_version_proposal_is_checked_before_squash(self):
        proposal = prepare.plan(self.base, "patch")
        files = version.version_files(proposal)
        branch, head, merged = "release/v0.1.1", "b" * 40, "c" * 40
        calls = []
        signed = True
        tree = "tested"
        main = self.base

        def github(endpoint, *, method=None, body=None, **kwargs):
            path = endpoint.removeprefix("repos/" + prepare.SOURCE + "/")
            if method:
                calls.append(path)
            if path == "commits/main":
                return {"sha": main}
            if path == "git/ref/heads/" + branch:
                return None
            if path == "git/refs":
                self.assertEqual(body, {"ref": "refs/heads/" + branch, "sha": self.base})
                return {"object": {"sha": self.base}}
            if path == "graphql":
                data = body["variables"]["input"]
                self.assertEqual(data["expectedHeadOid"], self.base)
                self.assertEqual({a["path"]: base64.b64decode(a["contents"]).decode()
                                  for a in data["fileChanges"]["additions"]}, files)
                return {"data": {"createCommitOnBranch": {"commit": {"oid": head}}}}
            if path in ("commits/" + head, "commits/" + merged):
                sha = path.split("/")[1]
                return dict(sha=sha, parents=[dict(sha=self.base)],
                            commit=dict(verification=dict(verified=signed), tree=dict(sha="tested" if sha == head else tree)),
                            files=[dict(filename=name, status="modified") for name in files])
            if path.startswith("contents/"):
                content = files[path.split("/")[1].split("?")[0]]
                return {"content": base64.b64encode(content.encode()).decode()}
            if path.startswith("pulls?"):
                return []
            if path == "pulls":
                return dict(number=15, html_url="version-pr", draft=False, base=dict(sha=self.base, ref="main"),
                            head=dict(sha=head, repo=dict(full_name=prepare.SOURCE)))
            self.assertEqual((method, path, body["sha"], body["merge_method"]), ("PUT", "pulls/15/merge", head, "squash"))
            return dict(merged=True, sha=merged)

        self.api.side_effect = github
        self.assertEqual(version.merge(proposal, files, lambda b, h: calls.append((b, h))), merged)
        self.assertEqual(calls, ["git/refs", "graphql", (branch, head), "pulls", "pulls/15/merge"])
        tree = "different"
        with self.assertRaisesRegex(ValueError, "tested source"):
            version.merge(proposal, files, lambda *_: None)
        calls.clear()
        signed = False
        with self.assertRaisesRegex(ValueError, "unverified"):
            version.merge(proposal, files, lambda *_: self.fail("Unverified PR ran"))
        self.assertNotIn("pulls", calls)
        signed = True
        def move(*_):
            nonlocal main
            main = merged

        with self.assertRaisesRegex(ValueError, "main changed"):
            version.merge(proposal, files, move)
        self.assertNotIn("pulls", calls)


class Checks(unittest.TestCase):
    def test_version_checks_must_pass_on_the_exact_branch(self):
        self.enterContext(redirect_stdout(io.StringIO()))
        run = dict(path=".github/workflows/check.yml", event="workflow_dispatch", head_branch="release/v0.1.1",
                   head_sha="a" * 40, status="completed", conclusion="success", run_attempt=1)
        for outcome in ("skipped", "failure", "success"):
            with patch.object(publish, "api", side_effect=[{"workflow_run_id": 4}, run,
                              {"jobs": [{"name": "check", "conclusion": outcome}]}]):
                if outcome == "success":
                    launch.check_version(run["head_branch"], run["head_sha"])
                else:
                    with self.assertRaisesRegex(ValueError, "checks"):
                        launch.check_version(run["head_branch"], run["head_sha"])

    def test_monitor_reports_only_verified_review_and_completion(self):
        run = dict(path=".github/workflows/public-release.yml", event="workflow_dispatch",
                   head_branch="main", status="waiting", run_attempt=1)
        pending = [{"environment": {"name": launch.ENVIRONMENT}}]
        with patch.object(publish, "api", side_effect=[run, pending]):
            self.assertEqual(drive.status(10), "waiting")
        with patch.object(publish, "api", side_effect=[run, []]), self.assertRaises(ValueError):
            drive.status(10)
        run.update(status="completed", conclusion="success")
        with patch.object(publish, "api", side_effect=[run, {"jobs": []}]), self.assertRaises(ValueError):
            drive.status(10)
        jobs = [{"name": name, "conclusion": "success"} for name in ("draft", "publish")]
        with patch.object(publish, "api", side_effect=[run, {"jobs": jobs}]):
            self.assertEqual(drive.status(10), "completed")


if __name__ == "__main__":
    unittest.main()
