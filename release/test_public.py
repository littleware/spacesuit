"""TC-SEC-PLATFORM-009: signed input boundaries and publication transitions."""

import argparse
from contextlib import ExitStack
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


class ImageChecks(unittest.TestCase):
    def setUp(self):
        self.platforms = {"amd64": "sha256:" + "a" * 64, "arm64": "sha256:" + "b" * 64}
        self.index = {"manifests": [
            {"platform": {"os": "linux", "architecture": arch}, "digest": digest}
            for arch, digest in self.platforms.items()
        ] + [{"platform": {"os": "unknown", "architecture": "unknown"}, "digest": "sha256:" + "c" * 64}]}
        self.raw = json.dumps(self.index).encode()
        self.images = {"spacesuit-base": "sha256:" + hashlib.sha256(self.raw).hexdigest()}
        self.reference = "ghcr.io/owner/spacesuit@"

    def test_anonymous_downloads_use_each_signed_child_digest(self):
        digest = self.images["spacesuit-base"]
        pulls = {}

        def command(*args, env=None):
            if args[1] == "buildx":
                if "--raw" in args:
                    return self.raw
                key = "SPDX" if "SBOM" in args[-1] else "SLSA"
                return json.dumps({"linux/" + arch: {key: "present"} for arch in self.platforms}).encode()
            self.assertEqual(list(Path(env["DOCKER_CONFIG"]).iterdir()), [])
            if args[1] == "manifest":
                self.assertEqual(args, ("docker", "manifest", "inspect", self.reference + digest))
                return self.raw
            self.assertEqual(args[:3], ("docker", "pull", "--platform"))
            self.assertNotIn(args[3], pulls)
            pulls[args[3]] = args[4]

        with patch.object(publish, "command", side_effect=command), \
                patch.object(publish, "package_versions", return_value=[{"name": digest}]):
            verified = public.verify_images("owner/spacesuit", {"images": self.images}, "Organization")
            public.verify_anonymous_images("owner/spacesuit", self.images, verified)
        self.assertEqual(pulls, {"linux/" + a: self.reference + d for a, d in self.platforms.items()})

    def test_incomplete_duplicate_or_invalid_descriptors_are_rejected(self):
        amd, arm, _ = self.index["manifests"]
        for manifests in ([amd], [amd, amd, arm], [amd, amd], [amd, arm | {"digest": amd["digest"]}],
                          [amd, arm | {"digest": "latest"}], [amd, arm | {"digest": None}]):
            with self.subTest(manifests=manifests), self.assertRaises(ValueError):
                public.platform_digests({"manifests": manifests})

    def test_registry_cannot_substitute_the_signed_index(self):
        with patch.object(publish, "command", return_value=self.raw + b" "), \
                patch.object(publish, "package_versions", return_value=[{"name": self.images["spacesuit-base"]}]):
            with self.assertRaisesRegex(ValueError, "index bytes differ"):
                public.verify_images("owner/spacesuit", {"images": self.images}, "Organization")

    def test_index_must_be_accessible_without_credentials(self):
        with patch.object(publish, "command", side_effect=ValueError("manifest unavailable")):
            with self.assertRaisesRegex(ValueError, "Anonymous index lookup failed for spacesuit-base"):
                public.verify_anonymous_images("owner/spacesuit", self.images, {"spacesuit-base": self.platforms})

    def test_different_anonymous_platform_mapping_stops_before_pull(self):
        self.index["manifests"][0]["digest"] = "sha256:" + "d" * 64
        with patch.object(publish, "command", return_value=json.dumps(self.index)) as command:
            with self.assertRaisesRegex(ValueError, "differ from the signed index"):
                public.verify_anonymous_images("owner/spacesuit", self.images, {"spacesuit-base": self.platforms})
            self.assertEqual(command.call_count, 1)

    def test_anonymous_pull_failure_names_the_platform(self):
        with patch.object(publish, "command", side_effect=[self.raw, b"", ValueError("pull failed")]):
            with self.assertRaisesRegex(ValueError, "spacesuit-base on linux/arm64"):
                public.verify_anonymous_images("owner/spacesuit", self.images, {"spacesuit-base": self.platforms})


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

    def test_local_check_is_read_only_and_cannot_publish_without_review(self):
        args = argparse.Namespace(repository="owner/spacesuit", revision=REVISION, assets=self.root,
                                  checksums_sha256=self.checksum, candidate_run=42, tap_run=51,
                                  tap_head=HEAD, tap_repository="owner/homebrew-spacesuit", execute=False, stage_only=False)
        def read(endpoint, *, missing=False):
            if "/git/ref/tags/" in endpoint:
                return None
            return {"private": False, "visibility": "public", "owner": {"type": "User"}}
        with ExitStack() as stack:
            for function in ("verify_candidate", "verify_provenance", "verify_images", "verify_anonymous_images"):
                stack.enter_context(patch.object(public, function))
            promotion = stack.enter_context(patch.object(public, "promote_images"))
            stack.enter_context(patch.object(publish, "verify_tap"))
            stack.enter_context(patch.object(publish, "formula", return_value=b'version "0.1.0"'))
            stack.enter_context(patch.object(publish, "image_state", return_value=[]))
            stack.enter_context(patch.object(publish, "api", side_effect=read))
            stack.enter_context(patch.object(public.stage, "api", return_value=[]))
            upload = stack.enter_context(patch.object(public.stage, "stage"))
            self.assertEqual(public.publish_release(args)["status"], "checked")
            args.execute = True
            for identifier in (None, 0, True):
                with self.assertRaisesRegex(ValueError, "approved release draft"):
                    public.publish_release(args, approved_release=identifier)
            upload.assert_not_called()
            promotion.assert_not_called()


if __name__ == "__main__":
    unittest.main()
