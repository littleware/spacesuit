"""TC-SEC-PLATFORM-009: signed input boundaries and publication transitions."""

import argparse
from contextlib import ExitStack
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import public
import publish


REVISION = "a" * 40
HEAD = "b" * 40
IMAGES = {name: "sha256:" + str(index) * 64 for index, name in enumerate(
    ("spacesuit-base", "spacesuit-radio-hub", "spacesuit-runtime-controller", "spacesuit-network-engine"), 1)}


def bundle(root):
    payload = {name: b"licensed payload" for name in (
        "LICENSE", "THIRD_PARTY_NOTICES.txt", "RUST_LIBRARY_LICENSES.html")}
    payload["payload/collaboration.bundle.json"] = b'{"fixture": "shared payload"}'
    manifest = {"schema": "spacesuit.release-package/v2", "productVersion": "0.1.0",
                "sourceRevision": REVISION, "target": "x86_64-pc-windows-msvc", "distributionTrust": "authenticode",
                "files": [{"path": name, "sha256": hashlib.sha256(data).hexdigest()} for name, data in payload.items()]}
    (root / "collaboration.bundle.json").write_bytes(payload["payload/collaboration.bundle.json"])
    with zipfile.ZipFile(root / "spacesuit-0.1.0-windows-x86_64.zip", "w") as archive:
        archive.writestr("release-manifest.json", json.dumps(manifest))
        for name, data in payload.items():
            archive.writestr(name, data)
    for architecture, target in (("arm64", "aarch64-apple-darwin"), ("x86_64", "x86_64-apple-darwin")):
        name = f"spacesuit-0.1.0-macos-{architecture}"
        (root / (name + ".dmg")).write_bytes(b"fixture: native signatures are verified on the native candidate runner")
        (root / (name + ".manifest.json")).write_text(json.dumps(manifest | {
            "distributionTrust": "developer-id-notarized", "target": target}))
    for archive in list(root.glob("*.zip")) + list(root.glob("*.dmg")):
        (root / (archive.name + ".sha256")).write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
    (root / "spacesuit-source.tar.gz").write_bytes(b"source fixture")
    (root / "release-provenance.sigstore.jsonl").write_text('{"fixture": "verification delegated to gh"}')
    (root / "release-notes.md").write_text("Spacesuit release\n")
    (root / "dependencies.cdx.json").write_text(json.dumps({"bomFormat": "CycloneDX", "components": [{"name": "example"}]}))
    metadata = {"sourceRevision": REVISION, "version": "0.1.0", "candidateRun": 42, "candidateAttempt": 2, "images": dict(IMAGES)}
    (root / "release.json").write_text(json.dumps(metadata))
    return metadata


def freeze(root):
    sums = "".join(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"
                   for path in sorted(root.iterdir()) if path.name != "SHA256SUMS")
    (root / "SHA256SUMS").write_bytes(sums.encode())
    return hashlib.sha256(sums.encode()).hexdigest()


class PublicRelease(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.metadata = bundle(self.root)
        self.checksum = freeze(self.root)

    def test_frozen_signed_bundle_and_substitution_boundaries(self):
        self.assertEqual(public.frozen_bundle(self.root, self.checksum, REVISION, 42)[0], "0.1.0")
        for revision, candidate, checksum in (("c" * 40, 42, self.checksum), (REVISION, 43, self.checksum),
                                                (REVISION, 42, "d" * 64)):
            with self.assertRaises(ValueError):
                public.frozen_bundle(self.root, checksum, revision, candidate)
        (self.root / "release-notes.md").write_text("changed")
        with self.assertRaisesRegex(ValueError, "bytes differ"):
            public.frozen_bundle(self.root, self.checksum, REVISION, 42)

    def test_signed_bundle_rejects_unsigned_or_wrong_architecture_and_incomplete_images(self):
        path = self.root / "spacesuit-0.1.0-macos-arm64.manifest.json"
        original = json.loads(path.read_text())
        for change in ({"distributionTrust": "unsigned-precheck"}, {"target": "x86_64-apple-darwin"}):
            path.write_text(json.dumps(original | change))
            with self.assertRaises(ValueError):
                public.frozen_bundle(self.root, freeze(self.root), REVISION, 42)
        path.write_text(json.dumps(original))
        del self.metadata["images"]["spacesuit-network-engine"]
        (self.root / "release.json").write_text(json.dumps(self.metadata))
        with self.assertRaisesRegex(ValueError, "four immutable"):
            public.frozen_bundle(self.root, freeze(self.root), REVISION, 42)

    def test_homebrew_resource_must_match_both_native_packages(self):
        (self.root / "collaboration.bundle.json").write_text("different payload")
        with self.assertRaisesRegex(ValueError, "payloads differ"):
            public.frozen_bundle(self.root, freeze(self.root), REVISION, 42)

    def test_candidate_requires_exact_attempt_source_and_all_native_jobs(self):
        run = dict(head_sha=REVISION, head_branch="main", path=".github/workflows/release-candidate.yml",
                   event="workflow_dispatch", run_attempt=2, status="completed", conclusion="success")
        jobs = [{"name": name, "conclusion": "success"} for name in (
            "Signed Windows package", "Signed macOS (macos-15)", "Signed macOS (macos-15-intel)",
            "Assemble and scan every candidate platform", "Freeze signed release bundle")]
        def api(endpoint):
            return {"jobs": jobs} if "/jobs?" in endpoint else run
        with patch.object(publish, "api", side_effect=api):
            public.verify_candidate("owner/spacesuit", REVISION, self.metadata)
            for key, value in (("head_sha", HEAD), ("run_attempt", 3), ("head_branch", "feature"), ("conclusion", "failure")):
                old, run[key] = run[key], value
                with self.assertRaises(ValueError):
                    public.verify_candidate("owner/spacesuit", REVISION, self.metadata)
                run[key] = old
            jobs[2]["conclusion"] = "skipped"
            with self.assertRaisesRegex(ValueError, "Every signed"):
                public.verify_candidate("owner/spacesuit", REVISION, self.metadata)

    def test_read_only_partial_retry_stage_and_old_release(self):
        args = argparse.Namespace(repository="owner/spacesuit", revision=REVISION, assets=self.root,
                                  checksums_sha256=self.checksum, candidate_run=42, tap_run=51,
                                  tap_head=HEAD, tap_repository="owner/homebrew-spacesuit", execute=False, stage_only=False)
        releases, writes, tags = [], [], []
        def api(endpoint, *, method=None, body=None, **unused):
            if method:
                writes.append((endpoint, deepcopy(body)))
                if endpoint.endswith("/git/refs"):
                    tags.append(body)
                elif endpoint.endswith("/releases"):
                    releases.append(body | {"id": 17})
                    return releases[0]
                else:
                    releases[0].update(body)
                return None
            if "/git/ref/tags/" in endpoint:
                return tags[0] if tags else None
            return {"private": False, "visibility": "public", "owner": {"type": "User"}}
        with ExitStack() as stack:
            for function in ("verify_candidate", "verify_provenance", "verify_images", "verify_anonymous_images"):
                stack.enter_context(patch.object(public, function))
            anonymous = stack.enter_context(patch.object(public, "verify_anonymous_assets"))
            promotion = stack.enter_context(patch.object(public, "promote_images"))
            stack.enter_context(patch.object(publish, "verify_tap"))
            stack.enter_context(patch.object(publish, "formula", return_value=b'version "0.1.0"'))
            stack.enter_context(patch.object(publish, "image_state", return_value=[]))
            stack.enter_context(patch.object(publish, "api", side_effect=api))
            stack.enter_context(patch.object(public.stage, "api", side_effect=lambda *a, **k: deepcopy(releases)))
            stack.enter_context(patch.object(public.stage, "check_source"))
            stack.enter_context(patch.object(public.stage, "verify_assets"))
            upload = stack.enter_context(patch.object(public.stage, "stage"))
            commands = stack.enter_context(patch.object(publish, "command", return_value=IMAGES["spacesuit-base"].encode()))
            self.assertEqual(public.publish_release(args)["status"], "checked")
            self.assertEqual(writes, [])
            upload.assert_not_called()
            args.execute = True
            upload.side_effect = ValueError("partial upload")
            with self.assertRaisesRegex(ValueError, "partial upload"):
                public.publish_release(args)
            self.assertTrue(releases[0]["draft"])
            promotion.assert_not_called()
            upload.side_effect = None
            args.stage_only = True
            self.assertEqual(public.publish_release(args)["status"], "staged-public-prerelease")
            self.assertTrue(releases[0]["prerelease"])
            promotion.assert_not_called()
            commands.assert_not_called()
            args.stage_only = False
            anonymous.side_effect = ValueError("anonymous download unavailable")
            with self.assertRaisesRegex(ValueError, "anonymous download"):
                public.publish_release(args)
            self.assertTrue(releases[0]["prerelease"])
            commands.assert_not_called()
            anonymous.side_effect = None
            def command(*arguments):
                if "inspect" in arguments:
                    reference = arguments[4]
                    component = next(key for key, name in publish.COMPONENTS.items() if reference.endswith("/" + name + ":latest"))
                    return IMAGES[component].encode()
                return b""
            commands.side_effect = command
            result = public.publish_release(args)
            self.assertEqual(result["status"], "published-public")
            self.assertTrue(result["latest"])
            self.assertEqual(sum("create" in call.args for call in commands.call_args_list), 4)
            commands.reset_mock()
            releases.append({"tag_name": "v0.2.0", "draft": False, "prerelease": False})
            result = public.publish_release(args)
            self.assertEqual(result["status"], "published-public")
            self.assertFalse(result["latest"])
            self.assertFalse(releases[0]["prerelease"])
            commands.assert_not_called()
            self.assertEqual(sum(endpoint.endswith("/releases") for endpoint, _ in writes), 1)


if __name__ == "__main__":
    unittest.main()
