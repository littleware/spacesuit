"""TC-ACC-PLATFORM-001: release identity and unsigned private delivery boundaries."""

from copy import deepcopy
import unittest

from render import render


REPOSITORY = "littleware/spacesuit"
REVISION = "1234567890abcdef1234567890abcdef12345678"
VERSION = "0.1.0"


def release(unsigned=False):
    tag = f"homebrew-test-{REVISION[:12]}" if unsigned else f"v{VERSION}"
    suffix = "-unsigned-precheck" if unsigned else ""
    assets = []
    for asset_id, architecture in enumerate(("arm64", "x86_64"), 1):
        name = f"spacesuit-{VERSION}-macos-{architecture}{suffix}.dmg"
        assets.append({
            "name": name, "id": asset_id, "size": 1024, "state": "uploaded",
            "digest": "sha256:" + str(asset_id) * 64,
            "url": f"https://api.github.com/repos/{REPOSITORY}/releases/assets/{asset_id}",
            "browser_download_url": f"https://github.com/{REPOSITORY}/releases/download/{tag}/{name}",
        })
    return {"tag_name": tag, "prerelease": unsigned, "draft": False, "assets": assets}


class FormulaRendering(unittest.TestCase):
    def test_public_and_private_downloads(self):
        public = render(REPOSITORY, VERSION, REVISION, release())
        private = render(REPOSITORY, VERSION, REVISION, release(), private=True)
        self.assertIn(f'/releases/download/v{VERSION}/', public)
        self.assertNotIn('GitHubPrivateRepositoryDownloadStrategy', public)
        self.assertIn('/releases/assets/1', private)
        self.assertIn('GitHubPrivateRepositoryDownloadStrategy', private)
        self.assertIn('sha256 "' + "2" * 64 + '"', private)

    def test_unsigned_formula_keeps_product_identity_and_visible_trust(self):
        formula = render(REPOSITORY, VERSION, REVISION, release(True), True, True)
        self.assertIn(f'version "{VERSION}-pre.{REVISION[:12]}"', formula)
        self.assertIn(f'assert_equal "{VERSION}", identity.fetch("productVersion")', formula)
        self.assertIn(f'assert_equal "{REVISION}"', formula)
        self.assertIn('Unsigned private test build', formula)

    def test_unsigned_requires_explicit_private_prerelease(self):
        for changes in ({"prerelease": False}, {"draft": True}, {"prerelease": None},
                        {"tag_name": f"v{VERSION}"}, {"tag_name": "homebrew-test-deadbeef0000"}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                render(REPOSITORY, VERSION, REVISION, release(True) | changes, True, True)
        with self.assertRaises(ValueError):
            render(REPOSITORY, VERSION, REVISION, release(True), False, True)
        with self.assertRaises(ValueError):
            render(REPOSITORY, VERSION, REVISION, release(True), True, False)

    def test_asset_substitution_and_ambiguity_are_rejected(self):
        original = release(True)
        variants = []
        for key, value in (("digest", "sha256:unknown"), ("id", True), ("size", 0),
                           ("state", "new"), ("url", "https://example.invalid/asset"),
                           ("browser_download_url", "https://example.invalid/package.dmg")):
            modified = deepcopy(original)
            modified["assets"][0][key] = value
            variants.append(modified)
        variants.extend([original | {"assets": original["assets"][1:]},
                         original | {"assets": original["assets"] * 2}])
        for candidate in variants:
            with self.subTest(candidate=candidate), self.assertRaises(ValueError):
                render(REPOSITORY, VERSION, REVISION, candidate, True, True)


if __name__ == "__main__":
    unittest.main()
