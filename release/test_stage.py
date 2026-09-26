"""TC-SEC-PLATFORM-009: immutable asset staging, read-only checks and retries."""

from copy import deepcopy
import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import stage


REPOSITORY = "owner/spacesuit"
TAG = "v0.1.0"
REVISION = "1234567890abcdef1234567890abcdef12345678"


class GithubFixture:
    def __init__(self):
        self.release = {"id": 1, "tag_name": TAG, "draft": True}
        self.commit = REVISION
        self.annotated = False
        self.assets = []
        self.bytes = {}
        self.uploaded = []
        self.fail_name = None
        self.extra_releases = []

    def add(self, name, data):
        asset_id = len(self.assets) + 1
        self.assets.append({"id": asset_id, "name": name, "state": "uploaded",
                            "size": len(data), "digest": "sha256:" + hashlib.sha256(data).hexdigest()})
        self.bytes[asset_id] = data

    def api(self, endpoint, paginate=False):
        if "/git/ref/" in endpoint:
            obj = {"type": "tag", "sha": "a" * 40} if self.annotated else {"type": "commit", "sha": self.commit}
            return {"ref": f"refs/tags/{TAG}", "object": obj}
        if "/git/tags/" in endpoint:
            return {"object": {"type": "commit", "sha": self.commit}}
        if endpoint.endswith("/releases?per_page=100") and paginate:
            return deepcopy([self.release, *self.extra_releases])
        if endpoint.endswith("/assets?per_page=100") and paginate:
            return deepcopy(self.assets)
        raise AssertionError(f"Unexpected metadata operation: {endpoint}")

    def gh(self, *arguments, output=None):
        if "POST" in arguments:
            path = Path(arguments[arguments.index("--input") + 1])
            if path.name == self.fail_name:
                raise ValueError("Simulated interrupted upload")
            if any(asset["name"] == path.name for asset in self.assets):
                raise AssertionError("Existing asset was uploaded again")
            self.add(path.name, path.read_bytes())
            self.uploaded.append(path.name)
            return b"{}"
        endpoint = next((value for value in arguments if "/releases/assets/" in value), None)
        if endpoint and output is not None:
            output.write(self.bytes[int(endpoint.rsplit("/", 1)[1])])
            return None
        raise AssertionError(f"Unexpected mutation or download: {arguments}")


class Staging(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.directory = Path(scratch.name)
        self.files = {"spacesuit.zip": b"one package", "spacesuit.zip.sha256": b"one checksum"}
        for name, data in self.files.items():
            (self.directory / name).write_bytes(data)
        self.github = GithubFixture()
        for name in ("api", "gh"):
            patched = patch.object(stage, name, getattr(self.github, name))
            patched.start()
            self.addCleanup(patched.stop)

    def run_stage(self, upload=False):
        return stage.stage(REPOSITORY, TAG, REVISION, self.directory, upload)

    def complete(self):
        for name, data in self.files.items():
            self.github.add(name, data)

    def test_published_bytes_and_annotated_tag_are_verified_without_writes(self):
        self.complete()
        self.github.release["draft"] = False
        self.github.annotated = True
        result = self.run_stage(upload=True)
        self.assertEqual(result["verifiedAssets"], sorted(self.files))
        self.assertEqual(result["uploadedAssets"], [])
        self.assertEqual(self.github.uploaded, [])

    def test_incomplete_check_does_not_upload(self):
        with self.assertRaisesRegex(ValueError, "checking does not upload"):
            self.run_stage()
        self.assertEqual(self.github.uploaded, [])

    def test_interrupted_draft_upload_resumes_only_missing_files(self):
        self.github.fail_name = "spacesuit.zip.sha256"
        with self.assertRaisesRegex(ValueError, "interrupted"):
            self.run_stage(upload=True)
        self.assertEqual(self.github.uploaded, ["spacesuit.zip"])
        self.github.fail_name = None
        result = self.run_stage(upload=True)
        self.assertEqual(result["uploadedAssets"], ["spacesuit.zip.sha256"])
        self.assertEqual(self.github.uploaded, sorted(self.files))
        self.assertTrue(self.github.release["draft"])
        self.assertEqual(self.run_stage(upload=True)["uploadedAssets"], [])

    def test_wrong_source_and_incomplete_published_release_reject_before_upload(self):
        self.github.commit = "0" * 40
        with self.assertRaisesRegex(ValueError, "frozen source"):
            self.run_stage(upload=True)
        self.github.commit = REVISION
        self.github.release["draft"] = False
        with self.assertRaisesRegex(ValueError, "already-published"):
            self.run_stage(upload=True)
        self.assertEqual(self.github.uploaded, [])

    def test_conflicting_ambiguous_or_unknown_assets_reject_before_upload(self):
        self.github.add("spacesuit.zip", self.files["spacesuit.zip"])
        original = deepcopy(self.github.assets)
        variants = []
        for key, value in (("size", 2), ("digest", "sha256:" + "0" * 64),
                           ("state", "starter"), ("id", True), ("name", "unexpected.txt")):
            modified = deepcopy(original)
            modified[0][key] = value
            variants.append(modified)
        variants.append(original * 2)
        for assets in variants:
            with self.subTest(assets=assets), self.assertRaises(ValueError):
                self.github.assets = assets
                self.run_stage(upload=True)
        self.assertEqual(self.github.uploaded, [])

    def test_wrong_downloaded_bytes_reject_even_when_metadata_matches(self):
        self.github.add("spacesuit.zip", self.files["spacesuit.zip"])
        self.github.bytes[1] = b"wrong bytes"
        with self.assertRaisesRegex(ValueError, "Downloaded asset bytes differ"):
            self.run_stage(upload=True)
        self.assertEqual(self.github.uploaded, [])

    def test_failed_read_and_changed_draft_prevent_upload(self):
        with patch.object(stage, "api", side_effect=ValueError("unavailable")):
            with self.assertRaisesRegex(ValueError, "unavailable"):
                self.run_stage(upload=True)
        original = self.github.api
        reads = 0

        def change_release(endpoint, paginate=False):
            nonlocal reads
            if endpoint.endswith("/releases?per_page=100"):
                reads += 1
                if reads > 1:
                    self.github.release["draft"] = False
            return original(endpoint, paginate)

        with patch.object(stage, "api", side_effect=change_release):
            with self.assertRaisesRegex(ValueError, "Release changed"):
                self.run_stage(upload=True)
        self.assertEqual(self.github.uploaded, [])

    def test_ambiguous_release_lookup_rejects_before_upload(self):
        self.github.extra_releases = [self.github.release | {"id": 2}]
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            self.run_stage(upload=True)
        self.assertEqual(self.github.uploaded, [])

    def test_non_file_or_hidden_input_is_rejected(self):
        (self.directory / ".hidden").write_bytes(b"unexpected")
        with self.assertRaisesRegex(ValueError, "regular files"):
            self.run_stage(upload=True)
        (self.directory / ".hidden").unlink()
        (self.directory / "directory").mkdir()
        with self.assertRaisesRegex(ValueError, "regular files"):
            self.run_stage(upload=True)
        self.assertEqual(self.github.uploaded, [])


if __name__ == "__main__":
    unittest.main()
