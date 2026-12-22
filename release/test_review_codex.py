"""Candidate policy tests using a synthetic lock and recorded workspace identities."""
import contextlib
import hashlib
import io
import unittest
from unittest.mock import patch

import review_codex


class CodexWorkspace(unittest.TestCase):
    def setUp(self):
        self.lock = b"test-only workspace"
        self.inputs = dict(review_codex.REVIEWED, lock=hashlib.sha256(self.lock).hexdigest())
        self.enterContext(patch.object(review_codex, "REVIEWED", self.inputs))
        self.summary = self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.result = {
            "Target": "Cargo.lock", "Class": "lang-pkgs", "Type": "cargo",
            "Packages": [{"Name": name, "Version": "0.25.2"}
                         for name in ("hickory-proto", "hickory-resolver")],
            "Vulnerabilities": [
                {"VulnerabilityID": "GHSA-3v94-mw7p-v465", "PkgName": "hickory-proto",
                 "InstalledVersion": "0.25.2", "Severity": "HIGH"},
                {"VulnerabilityID": "GHSA-5j98-2g5x-46v6", "PkgName": "hickory-resolver",
                 "InstalledVersion": "0.25.2", "Severity": "HIGH"},
            ],
        }
        self.report = {"SchemaVersion": 2, "Results": [self.result]}

    def test_review_keeps_both_matches_visible_and_accepts_a_clean_report(self):
        review_codex.review(self.inputs, self.lock, self.report)
        for item in self.result.pop("Vulnerabilities"):
            self.assertIn(item["VulnerabilityID"], self.summary.getvalue())
        review_codex.review(self.inputs, self.lock, self.report)

    def test_each_changed_input_or_lock_byte_blocks(self):
        for key in self.inputs:
            with self.subTest(key=key), self.assertRaises(ValueError):
                review_codex.review({**self.inputs, key: "changed"}, self.lock, self.report)
        with self.assertRaises(ValueError):
            review_codex.review(self.inputs, self.lock + b"!", self.report)

    def test_additional_or_changed_findings_block_even_with_reviewed_matches(self):
        findings = self.result["Vulnerabilities"]
        for key, value in (("VulnerabilityID", "other"), ("PkgName", "other"),
                           ("InstalledVersion", "0.25.3"), ("Severity", "CRITICAL")):
            findings.append({**findings[0], key: value})
            with self.subTest(field=key), self.assertRaises(ValueError):
                review_codex.review(self.inputs, self.lock, self.report)
            findings.pop()
        self.assertIn("Blocked", self.summary.getvalue())

    def test_unexpected_or_missing_results_fail(self):
        for change in ({"SchemaVersion": 3}, {"Results": []}, {"Results": [self.result] * 2}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                review_codex.review(self.inputs, self.lock, {**self.report, **change})
        for key, value in (("Target", "product/Cargo.lock"), ("Class", "os-pkgs"),
                           ("Type", "other"), ("Packages", []), ("Vulnerabilities", None)):
            with self.subTest(field=key), self.assertRaises(ValueError):
                result = {**self.result, key: value}
                review_codex.review(self.inputs, self.lock, {**self.report, "Results": [result]})


if __name__ == "__main__":
    unittest.main()
