"""TC-ACC-PLATFORM-002: bounded static checks of the authored public content.

Run with the existing specification-tool environment (PyYAML and jsonschema).
Rendering, examples and accepted release evidence remain separate checks.
"""

import hashlib
import json
from pathlib import Path
import re
import unittest
from urllib.parse import unquote, urlsplit

import yaml
from jsonschema import Draft202012Validator


ROOT = Path(__file__).resolve().parents[1]
MANIFEST = Path("spec/system/interfaces/platform/public-content-manifest.yaml")


class PublicContentTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = yaml.safe_load((ROOT / MANIFEST).read_text(encoding="utf-8"))
        cls.paths = {page["path"] for page in cls.manifest["pages"]}
        cls.assets = []
        for asset in cls.manifest["assets"]:
            cls.assets.append((asset["sourcePath"], asset["sourceDigest"]))
            cls.assets.extend((item["path"], item["digest"]) for item in asset["exports"])
        cls.paths.update(path for path, _ in cls.assets)
        cls.paths.discard(MANIFEST.as_posix())

    def declared_file(self, relative):
        path = (ROOT / relative).resolve()
        self.assertTrue(path.is_relative_to(ROOT), relative)
        self.assertFalse(Path(relative).is_absolute(), relative)
        self.assertTrue(path.is_file(), relative)
        return path

    def test_manifest_schema(self):
        schema = json.loads((ROOT / MANIFEST.parent / "schema.json").read_text(encoding="utf-8"))
        Draft202012Validator.check_schema(schema)
        Draft202012Validator(schema).validate(self.manifest)

    def test_declared_files_and_asset_bytes(self):
        for relative in self.paths:
            with self.subTest(path=relative):
                self.declared_file(relative)
        for relative, expected in self.assets:
            with self.subTest(asset=relative):
                actual = hashlib.sha256(self.declared_file(relative).read_bytes()).hexdigest()
                self.assertEqual("sha256:" + actual, expected)

    def test_content_revision(self):
        # IFC-PLATFORM-PUBLIC-CONTENT-001 INV-10, using the recorded digest as
        # the independent expectation, not a value supplied by production code.
        digest = hashlib.sha256(b"spacesuit-public-content-v1\0")
        digest.update(len(self.paths).to_bytes(8, "big"))
        for relative in sorted(self.paths, key=lambda value: value.encode("utf-8")):
            path_bytes = relative.encode("utf-8")
            content = self.declared_file(relative).read_bytes()
            content = content.replace(b"\r\n", b"\n").replace(b"\r", b"\n")
            for value in (path_bytes, content):
                digest.update(len(value).to_bytes(8, "big"))
                digest.update(value)
        self.assertEqual("sha256:" + digest.hexdigest(), self.manifest["contentRevision"])

    def test_claims_reference_active_requirements(self):
        requirements = {}
        for path in (ROOT / "spec").rglob("*.md"):
            if "requirements" not in path.parts:
                continue
            text = path.read_text(encoding="utf-8")
            if text.startswith("---\n"):
                metadata = yaml.safe_load(text.split("---", 2)[1])
                requirements[metadata["id"]] = metadata
        for claim in self.manifest["claims"]:
            with self.subTest(claim=claim["claimId"]):
                refs = claim["requirementRefs"]
                self.assertTrue(refs)
                for ref in refs:
                    self.assertIn(ref, requirements)
                self.assertTrue(any(requirements[ref]["status"] == "active" for ref in refs))
                if claim.get("securityOrAvailabilityClaim"):
                    self.assertTrue(claim["evidenceBindings"])

    def test_kubernetes_hosting_and_development_have_distinct_evidence(self):
        pages = {page["pageId"]: page for page in self.manifest["pages"]}
        claims = {claim["claimId"]: claim for claim in self.manifest["claims"]}
        hosting = claims["CLAIM-KUBERNETES-HOSTING"]
        targets = claims["CLAIM-EXTERNAL-KUBERNETES"]

        self.assertEqual("WP-026", hosting["ownerWorkPackage"])
        self.assertEqual("PAGE-CONCEPT-KUBERNETES", hosting["sourcePageId"])
        self.assertIn("G12", {item["gate"] for item in hosting["evidenceBindings"]})
        self.assertEqual("WP-012", targets["ownerWorkPackage"])
        self.assertEqual("PAGE-GUIDE-KUBERNETES-TARGETS", targets["sourcePageId"])
        self.assertIn("G7", {item["gate"] for item in targets["evidenceBindings"]})
        for claim in (hosting, targets):
            source = pages[claim["sourcePageId"]]
            self.assertIn(claim["claimId"], source["claimIds"])
            title = self.declared_file(source["path"]).read_text(encoding="utf-8").splitlines()[0]
            self.assertEqual(claim["sourceAnchor"], title.removeprefix("# ").lower().replace(" ", "-"))
        for page in ("PAGE-ROOT-README", "PAGE-PROJECT-PRODUCT-SCOPE", "PAGE-REFERENCE-PLATFORM-MATRIX",
                     "PAGE-SITE-HOME", "PAGE-SITE-INSTALL", "PAGE-SITE-NEWS-LAUNCH"):
            with self.subTest(page=page):
                self.assertIn(hosting["claimId"], pages[page]["claimIds"])

    def test_public_punctuation_and_local_inline_link_paths(self):
        for relative in sorted(self.paths):
            path = self.declared_file(relative)
            if path.suffix not in (".md", ".svg"):
                continue
            content = path.read_text(encoding="utf-8")
            with self.subTest(path=relative):
                self.assertIsNone(re.search(r"\u2014|&mdash;|&#8212;|&#x2014;", content, re.I))
                if path.suffix != ".md":
                    continue
                for link in re.findall(r"!?\[[^\]]*\]\(([^)\n]+)\)", content):
                    parsed = urlsplit(link.strip().strip("<>").split(' "', 1)[0])
                    if parsed.scheme or parsed.netloc or not parsed.path:
                        continue
                    target = unquote(parsed.path)
                    resolved = ((ROOT / target.lstrip("/")) if target.startswith("/")
                                else path.parent / target).resolve()
                    self.assertTrue(resolved.is_relative_to(ROOT), (relative, link))
                    self.assertTrue(resolved.exists(), (relative, link))


if __name__ == "__main__":
    unittest.main()
