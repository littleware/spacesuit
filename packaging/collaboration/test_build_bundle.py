"""Exercise the native release packager's prebuilt-payload trust boundary."""
import base64
import copy
import hashlib
import json
import struct
import unittest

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


if __name__ == "__main__":
    unittest.main()
