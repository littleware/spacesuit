"""TC-SEC-PLATFORM-009: private destinations, frozen content and safe retries."""

import argparse
from copy import deepcopy
import hashlib
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import publish


REVISION = "a" * 40
HEAD = "b" * 40
TAG = "private-precheck-0.1.0-aaaaaaaaaaaa"


class Publication(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def test_checksum_list_rejects_paths_duplicates_case_collisions_and_empty(self):
        digest = "a" * 64
        self.assertEqual(publish.checksum_list(f"{digest}  package.zip\n".encode()),
                         {"package.zip": "sha256:" + digest})
        for data in (b"", f"{digest}  ../bad", f"{digest}  SHA256SUMS",
                     f"{digest}  a\n{digest}  A", f"{digest}  a\n{digest}  a"):
            with self.subTest(data=data), self.assertRaises(ValueError):
                publish.checksum_list(data.encode() if isinstance(data, str) else data)

    def test_public_repository_is_rejected(self):
        with patch.object(publish, "api", return_value={"private": False, "visibility": "public"}):
            with self.assertRaisesRegex(ValueError, "private repository"):
                publish.private_repo("owner/spacesuit")

    def test_image_destination_rejects_public_foreign_or_conflicting_content(self):
        image = {"spacesuit-base": {"digest": "sha256:" + "a" * 64}}
        for metadata in ({"visibility": "public"},
                         {"visibility": "private", "repository": {"full_name": "owner/other"}}):
            with patch.object(publish, "api", return_value=metadata), self.assertRaises(ValueError):
                publish.image_state("owner/spacesuit", TAG, image)
        record = {"name": "sha256:" + "c" * 64, "metadata": {"container": {"tags": [TAG]}}}
        with patch.object(publish, "package_versions", return_value=[record]):
            with self.assertRaisesRegex(ValueError, "conflicting"):
                publish.image_state("owner/spacesuit", TAG, image)
        record["name"] = image["spacesuit-base"]["digest"]
        with patch.object(publish, "package_versions", return_value=[record]):
            self.assertEqual(publish.image_state("owner/spacesuit", TAG, image), [])

    def test_private_owner_package_does_not_require_a_repository_link(self):
        package = {"name": "spacesuit", "owner": {"login": "owner"},
                   "visibility": "private", "package_type": "container"}
        for linked in (None, {"full_name": "owner/spacesuit"}):
            with patch.object(publish, "api", side_effect=[package | {"repository": linked}, []]):
                self.assertEqual(publish.package_versions("owner/spacesuit", "spacesuit-base"), [])
        for altered in (package | {"owner": {"login": "someone-else"}},
                        package | {"name": "another-package"},
                        package | {"visibility": "public"},
                        package | {"repository": {"full_name": "owner/another-repo"}}):
            with patch.object(publish, "api", return_value=altered), self.assertRaises(ValueError):
                publish.package_versions("owner/spacesuit", "spacesuit-base")

    def test_tap_requires_both_successful_jobs_and_matching_merged_formula(self):
        text = (f'revision: "{REVISION}"\narm64_sequoia: "' + "a" * 64 +
                '"\nsequoia: "' + "b" * 64 + '"').encode()
        run = {"head_sha": HEAD, "path": ".github/workflows/tests.yml", "event": "workflow_dispatch",
               "display_title": "Homebrew published", "status": "completed", "conclusion": "success"}
        jobs = [{"name": name, "conclusion": "success"} for name in publish.MAC_JOBS]

        def api(endpoint, **kwargs):
            if endpoint.endswith("/jobs?per_page=100"):
                return {"jobs": jobs}
            return run

        with patch.object(publish, "private_repo"), patch.object(publish, "api", side_effect=api), \
                patch.object(publish, "formula", return_value=text):
            self.assertEqual(publish.verify_tap(1, HEAD, REVISION), {"run": 1, "head": HEAD})
            for status in ("failure", "cancelled", "skipped"):
                jobs[0]["conclusion"] = status
                with self.assertRaisesRegex(ValueError, "Both native"):
                    publish.verify_tap(1, HEAD, REVISION)
            jobs[0]["conclusion"] = "success"
            run["head_sha"] = "c" * 40
            with self.assertRaises(ValueError):
                publish.verify_tap(1, HEAD, REVISION)
            run["head_sha"] = HEAD
            with patch.object(publish, "formula", side_effect=[text, text + b"changed"]):
                with self.assertRaisesRegex(ValueError, "differs"):
                    publish.verify_tap(1, HEAD, REVISION)

    def test_pending_tap_check_never_dispatches(self):
        with patch.object(publish, "private_repo"), patch.object(publish, "api", return_value={"workflow_runs": []}) as api:
            with self.assertRaisesRegex(ValueError, "pending"):
                publish.publish_tap(2, HEAD, REVISION, False)
            self.assertTrue(all(call.kwargs.get("method") != "POST" for call in api.call_args_list))

    def test_tap_retry_waits_for_new_run_instead_of_reusing_previous_failure(self):
        title = f"Publish bottles #2 @ {HEAD}"
        old = {"id": 10, "display_title": title, "status": "completed", "conclusion": "failure"}
        new = {"id": 11, "display_title": title, "status": "completed", "conclusion": "success"}
        responses = [{"workflow_runs": []}, {"workflow_runs": [old]}, None,
                     {"workflow_runs": [old]}, {"workflow_runs": [new, old]},
                     {"workflow_runs": [{"id": 12, "display_title": "Homebrew published", "head_sha": HEAD, "conclusion": "success"}]}]
        with patch.object(publish, "private_repo"), patch.object(publish, "api", side_effect=responses) as api, \
                patch.object(publish.time, "sleep") as sleep, \
                patch.object(publish, "verify_tap", return_value={"run": 12, "head": HEAD}):
            self.assertEqual(publish.publish_tap(2, HEAD, REVISION, True)["run"], 12)
            self.assertEqual(sum(c.kwargs.get("method") == "POST" for c in api.call_args_list), 1)
            sleep.assert_called_once_with(15)

    def test_native_package_source_and_payload_substitution_are_rejected(self):
        manifest = {"schema": "spacesuit.release-package/v2", "productVersion": "0.1.0",
                    "sourceRevision": REVISION, "target": "x86_64-pc-windows-msvc",
                    "files": [{"path": name, "sha256": hashlib.sha256(b"expected").hexdigest()}
                              for name in ("LICENSE", "THIRD_PARTY_NOTICES.txt", "RUST_LIBRARY_LICENSES.html")]}
        publish.validate_manifest(manifest, REVISION, manifest["target"])
        with self.assertRaises(ValueError):
            publish.validate_manifest(manifest, "c" * 40, manifest["target"])
        with zipfile.ZipFile(self.root / "spacesuit-0.1.0-windows-x86_64.zip", "w") as archive:
            archive.writestr("release-manifest.json", json.dumps(manifest))
            for item in manifest["files"]:
                archive.writestr(item["path"], b"substituted")
        with self.assertRaisesRegex(ValueError, "payload digest"):
            publish.native_packages(self.root, REVISION, {})

    def test_oci_archive_requires_all_components_matching_config_and_amd64(self):
        # WP-026 installation delivery includes the namespace engine.
        components = ("spacesuit-base", "spacesuit-radio-hub",
                      "spacesuit-runtime-controller", "spacesuit-network-engine")

        def make_archive(architecture="amd64", extra=False, selected=components):
            contents, descriptors, saved = {}, [], []

            def blob(value):
                data = json.dumps(value).encode()
                digest = hashlib.sha256(data).hexdigest()
                contents["blobs/sha256/" + digest] = data
                return "sha256:" + digest

            for component in selected:
                config = blob({"architecture": architecture, "os": "linux", "component": component})
                manifest = blob({"config": {"digest": config}})
                index = blob({"manifests": [{"digest": manifest, "platform": {"os": "linux", "architecture": architecture}}]})
                descriptors.append({"digest": index, "annotations": {"io.containerd.image.name": f"docker.io/library/{component}:test"}})
                saved.append({"RepoTags": [f"{component}:test"], "Config": "blobs/sha256/" + config[7:]})
            if extra:
                saved.append(saved[0])
            contents["index.json"] = json.dumps({"manifests": descriptors}).encode()
            contents["manifest.json"] = json.dumps(saved).encode()
            path = self.root / "images.tar.gz"
            with tarfile.open(path, "w:gz") as archive:
                for name, data in contents.items():
                    info = tarfile.TarInfo(name)
                    info.size = len(data)
                    archive.addfile(info, io.BytesIO(data))
            return path

        self.assertEqual(set(publish.image_archive(make_archive())), set(components))
        with self.assertRaisesRegex(ValueError, "AMD64"):
            publish.image_archive(make_archive("arm64"))
        with self.assertRaisesRegex(ValueError, "exactly 4"):
            publish.image_archive(make_archive(extra=True))
        with self.assertRaisesRegex(ValueError, "exactly 4"):
            publish.image_archive(make_archive(selected=components[:-1]))
        with self.assertRaisesRegex(ValueError, "Unexpected or repeated image component"):
            publish.image_archive(make_archive(selected=components[:-1] + ("unrecognized-image",)))

    def test_read_only_and_interrupted_publication_retry(self):
        args = argparse.Namespace(repository="owner/spacesuit", staging_tag="staging-test", tag=TAG,
                                  revision=REVISION, checksums_sha256="c" * 64, tap_head=HEAD,
                                  tap_run=1, tap_pr=0, execute=False)
        (self.root / "release-notes.md").write_text("Private rehearsal\n")
        records, mutations, uploads = [], [], []

        def api(endpoint, **kwargs):
            mutations.append((endpoint, kwargs))
            if kwargs["method"] == "POST":
                record = kwargs["body"] | {"id": 42}
                records.append(record)
                return record
            records[0].update(kwargs["body"])

        def stage(*unused, upload=False):
            if upload and not uploads:
                uploads.append("package")
                raise ValueError("interrupted after first asset")
            return {"releaseId": 42, "draft": records[0]["draft"], "verifiedAssets": ["package"]}

        with patch.object(publish, "private_repo"), patch.object(publish.stage, "check_source"), \
                patch.object(publish, "download_assets", return_value={}), \
                patch.object(publish, "native_packages", return_value="0.1.0"), \
                patch.object(publish, "image_archive", return_value={}), \
                patch.object(publish, "image_state", return_value=[]), \
                patch.object(publish.stage, "api", side_effect=lambda *a, **k: deepcopy(records)), \
                patch.object(publish.stage, "verify_assets"), patch.object(publish.stage, "local_assets", return_value={}), \
                patch.object(publish, "verify_tap", return_value={"run": 1, "head": HEAD}), \
                patch.object(publish, "publish_images") as images, \
                patch.object(publish, "api", side_effect=api), patch.object(publish.stage, "stage", side_effect=stage):
            self.assertEqual(publish.publish(args, self.root)["status"], "checked")
            self.assertEqual(mutations, [])
            images.assert_not_called()
            args.execute = True
            with self.assertRaisesRegex(ValueError, "interrupted"):
                publish.publish(args, self.root)
            self.assertTrue(records[0]["draft"])
            images.assert_not_called()
            images.side_effect = ValueError("registry unavailable")
            with self.assertRaisesRegex(ValueError, "registry unavailable"):
                publish.publish(args, self.root)
            self.assertTrue(records[0]["draft"])
            self.assertFalse(any(k["method"] == "PATCH" for _, k in mutations))
            images.side_effect = None
            self.assertEqual(publish.publish(args, self.root)["status"], "published-private-unsigned")
            self.assertFalse(records[0]["draft"])
            count = len(mutations)
            publish.publish(args, self.root)
            self.assertEqual(len(mutations), count)
            # The complete release retains all inputs after staging cleanup.
            args.staging_tag = args.tag
            publish.publish(args, self.root)
            self.assertEqual(len(mutations), count)
            self.assertEqual(sum(k["method"] == "POST" for _, k in mutations), 1)
            self.assertTrue(all(k["body"].get("make_latest") == "false" for _, k in mutations))
            records[0]["body"] += "modified"
            with self.assertRaisesRegex(ValueError, "metadata differs"):
                publish.publish(args, self.root)

if __name__ == "__main__":
    unittest.main()
