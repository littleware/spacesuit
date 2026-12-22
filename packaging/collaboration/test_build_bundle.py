"""Exercise the native release packager's prebuilt-payload trust boundary."""
import base64
import contextlib
import copy
import hashlib
import io
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch

import build_bundle
from build_bundle import ARTIFACTS, BUNDLE_LIMIT, TARGETS, unique_object, verify_bundle


def bundle_fixture():
    targets, files = [], []
    for architecture, _, machine in TARGETS:
        artifacts = []
        for name, (mode, _) in ARTIFACTS.items():
            data = bytearray(120)
            data[:6] = b"\x7fELF\x02\x01"
            struct.pack_into("<H", data, 18, machine)
            struct.pack_into("<Q", data, 32, 64)
            struct.pack_into("<HH", data, 54, 56, 1)
            if name == "SKILL.md":
                data = b"communication skill"
            artifacts.append({"name": name, "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data), "mode": mode})
            files.append({"architecture": architecture, "name": name, "data": base64.b64encode(data).decode("ascii")})
        targets.append({"architecture": architecture, "artifacts": artifacts})
    return {"manifest": {"version": 1, "release_version": "0.1.0", "targets": targets}, "files": files}


class BundleVerification(unittest.TestCase):
    def test_dual_build_uses_distinct_pinned_linux_manifests(self):
        with tempfile.TemporaryDirectory() as directory, patch.object(build_bundle.subprocess, "run") as run:
            root = Path(directory)
            (root / "rust-toolchain.toml").write_text('[toolchain]\nchannel = "1.100.1"\n')
            for platform in ("amd64", "arm64"):
                build_bundle.build_target(root, platform)
            with self.assertRaises(ValueError):
                build_bundle.build_target(root, "unknown")
            self.assertEqual(run.call_count, 2)
            images = set()
            for platform, call in zip(("amd64", "arm64"), run.call_args_list):
                command = call.args[0]
                self.assertEqual(command[command.index("--platform") + 1], f"linux/{platform}")
                image = command[command.index("cargo") - 1]
                self.assertRegex(image, r"^rust:1\.100\.1-alpine@sha256:[0-9a-f]{64}$")
                self.assertEqual(image.split("@")[1], build_bundle.RUST_BUILDER_DIGESTS[platform])
                images.add(image)
            self.assertEqual(len(images), 2)

    def test_size_limit_covers_the_complete_encoded_bundle(self):
        bundle = bundle_fixture()
        verify_bundle(bundle, "0.1.0")
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            root = Path(directory)
            build_bundle.write_bundle(bundle, root / "reference")
            size = (root / "reference").stat().st_size
            with patch.object(build_bundle, "BUNDLE_LIMIT", size):
                build_bundle.write_bundle(bundle, root / "at-limit")
            with patch.object(build_bundle, "BUNDLE_LIMIT", size - 1):
                with self.assertRaises(ValueError):
                    build_bundle.write_bundle(bundle, root / "oversized")
                self.assertFalse((root / "oversized").exists())

    def test_trusted_binding_covers_revision_and_exact_bundle_bytes(self):
        payload = json.dumps(bundle_fixture()).encode()
        with patch.object(build_bundle.subprocess, "check_output") as revision, patch.dict(os.environ, clear=True):
            revision.return_value = b"a" * 40
            with self.assertRaises(ValueError):
                build_bundle.require_binding(Path("."), payload)
            os.environ["SPACESUIT_COLLABORATION_BINDING"] = build_bundle.source_binding(Path("."), payload)
            build_bundle.require_binding(Path("."), payload)
            with self.assertRaises(ValueError):
                build_bundle.require_binding(Path("."), payload + b" ")
            revision.return_value = b"b" * 40
            with self.assertRaises(ValueError):
                build_bundle.require_binding(Path("."), payload)
            revision.return_value = b"a" * 64
            with self.assertRaises(ValueError):
                build_bundle.require_binding(Path("."), payload)

    def test_both_exact_static_targets_are_accepted(self):
        verify_bundle(bundle_fixture(), "0.1.0")

    def test_unknown_duplicate_missing_and_incompatible_fields_are_rejected(self):
        original = bundle_fixture()
        mutations = [
            lambda b: b.update(extra=True),
            lambda b: b["manifest"].update(version=True),
            lambda b: b["manifest"].update(release_version="0.2.0"),
            lambda b: b["manifest"]["targets"].pop(),
            lambda b: b["manifest"]["targets"][1].update(architecture="x86-64"),
            lambda b: b["manifest"]["targets"][0]["artifacts"][0].update(name="../worker"),
            lambda b: b["manifest"]["targets"][0]["artifacts"][0].update(mode=0o777),
            lambda b: b["manifest"]["targets"][0]["artifacts"][0].update(bytes=BUNDLE_LIMIT + 1),
            lambda b: b["manifest"]["targets"][0]["artifacts"][0].update(sha256="0" * 64),
            lambda b: b["files"][1].update(b["files"][0]),
            lambda b: b["files"][0].update(data="!" * len(b["files"][0]["data"])),
        ]
        for mutation in mutations:
            with self.subTest(mutation=mutations.index(mutation)):
                bundle = copy.deepcopy(original)
                mutation(bundle)
                with self.assertRaises(ValueError):
                    verify_bundle(bundle, "0.1.0")
        with self.assertRaises(ValueError):
            json.loads('{"version":1,"version":1}', object_pairs_hook=unique_object)

    def test_correct_digest_does_not_authorize_wrong_architecture_or_loader(self):
        for offset, value, fmt in [(18, 183, "<H"), (64, 3, "<I"), (32, 999999, "<Q")]:
            with self.subTest(offset=offset):
                bundle = bundle_fixture()
                data = bytearray(base64.b64decode(bundle["files"][0]["data"]))
                struct.pack_into(fmt, data, offset, value)
                bundle["files"][0]["data"] = base64.b64encode(data).decode("ascii")
                bundle["manifest"]["targets"][0]["artifacts"][0]["sha256"] = hashlib.sha256(data).hexdigest()
                with self.assertRaises(ValueError):
                    verify_bundle(bundle, "0.1.0")

    def test_assembly_requires_both_complete_correct_static_targets(self):
        for case in ("valid", "wrong-architecture", "missing-helper"):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                script = root / "packaging/collaboration/build_bundle.py"
                script.parent.mkdir(parents=True)
                (root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.0"\n')
                (root / "Cargo.lock").write_text("")
                (root / "rust-toolchain.toml").write_text('[toolchain]\nchannel = "1.100.1"\n')
                expected = bundle_fixture()
                for architecture, platform, _ in TARGETS:
                    release = root / "target/collaboration" / platform / "release"
                    release.mkdir(parents=True)
                    for entry in expected["files"]:
                        if entry["architecture"] != architecture:
                            continue
                        path = script.parent / "SKILL.md" if entry["name"] == "SKILL.md" else release / entry["name"]
                        path.write_bytes(base64.b64decode(entry["data"]))
                arm = root / "target/collaboration/arm64/release"
                if case == "wrong-architecture":
                    (arm / "spacesuit-collaboration-worker").write_bytes(base64.b64decode(expected["files"][0]["data"]))
                elif case == "missing-helper":
                    (arm / "spacesuit-collaborate").unlink()
                output = root / "bundle.json"
                with (
                    patch.dict(os.environ, {"GITHUB_OUTPUT": str(root / "job-output")}),
                    patch.object(build_bundle.subprocess, "check_output", return_value=b"a"*64),
                    patch.object(build_bundle, "__file__", str(script)),
                    patch.object(sys, "argv", ["build_bundle", "--output", str(output), "--assemble-only"]),
                    patch.object(build_bundle, "build_target", side_effect=AssertionError("assembly must not build")),
                    contextlib.redirect_stdout(io.StringIO()),
                ):
                    if case == "valid":
                        build_bundle.main()
                        self.assertEqual(json.loads(output.read_bytes()), expected)
                        binding = build_bundle.source_binding(root, output.read_bytes())
                        self.assertEqual((root / "job-output").read_text().strip(), f"binding={binding}")
                    else:
                        with self.assertRaises((ValueError, FileNotFoundError)):
                            build_bundle.main()
                        self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
