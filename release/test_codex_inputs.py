"""Verify source and package substitution is rejected before image assembly."""
import copy
import json
import unittest

import codex_inputs


class CodexInputs(unittest.TestCase):
    def setUp(self):
        self.tag = "rust-v1.2.3"
        self.commit = "a" * 40
        self.assets = []
        for i, arch in enumerate(("x86_64", "aarch64")):
            name = f"codex-package-{arch}-unknown-linux-musl.tar.gz"
            self.assets.append({
                "name": name, "digest": "sha256:" + str(i)*64,
                "browser_download_url": f"https://github.com/openai/codex/releases/download/{self.tag}/{name}",
            })
        self.lock = b'[[package]]\nname="codex-cli"\n[[package]]\nname="dependency"\nchecksum="test"\n'

    def fetch(self, endpoint, raw=False):
        if endpoint.startswith("releases/"):
            return json.dumps(dict(tag_name=self.tag, assets=self.assets))
        if endpoint == f"commits/{self.tag}":
            return json.dumps(dict(sha=self.commit))
        self.assertTrue(raw)
        self.assertEqual(endpoint, f"contents/codex-rs/Cargo.lock?ref={self.commit}")
        return self.lock

    def test_latest_and_pin_freeze_both_architectures_and_lock(self):
        for selector in ("latest", f"tags/{self.tag}"):
            values, data = codex_inputs.resolve(selector, self.fetch)
            self.assertEqual((values["amd64"], values["arm64"]), tuple(a["digest"] for a in self.assets))
            self.assertEqual(values["commit"], self.commit)
            self.assertEqual(data, self.lock)

    def test_substitutions_missing_and_duplicate_assets_fail(self):
        valid = copy.deepcopy(self.assets)
        for mutation in ("missing", "duplicate", "url", "hash"):
            self.assets = copy.deepcopy(valid)
            if mutation == "missing":
                self.assets.pop()
            elif mutation == "duplicate":
                self.assets.append(valid[0])
            elif mutation == "url":
                self.assets[0]["browser_download_url"] += "?redirect=1"
            else:
                self.assets[0]["digest"] = "sha256:short"
            with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                codex_inputs.resolve("latest", self.fetch)

    def test_wrong_tag_commit_and_empty_inventory_fail(self):
        for value in ("tags/rust-v1.2.4", "../latest"):
            with self.assertRaises(ValueError):
                codex_inputs.resolve(value, self.fetch)
        self.lock = b"package = []"
        with self.assertRaises(ValueError):
            codex_inputs.resolve("latest", self.fetch)
        self.commit = "main"
        with self.assertRaises(ValueError):
            codex_inputs.resolve("latest", self.fetch)


if __name__ == "__main__":
    unittest.main()
