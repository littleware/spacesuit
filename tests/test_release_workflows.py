"""Check how the release jobs receive signing and publication settings."""
from pathlib import Path
import unittest

import yaml


WORKFLOWS = Path(__file__).resolve().parents[1] / ".github" / "workflows"


def jobs(filename):
    return yaml.safe_load((WORKFLOWS / filename).read_text(encoding="utf-8"))["jobs"]


class ReleaseSecrets(unittest.TestCase):
    def assert_secret(self, bindings, name, secret=None):
        # A misconfigured literal must not end up in the failure message.
        expected = "${{ secrets." + (secret or name) + " }}"
        if bindings.get(name) != expected:
            self.fail(f"{name} must use {expected}")

    def test_windows_signing(self):
        job = jobs("release-candidate.yml")["windows-signed"]
        self.assertEqual(job["environment"], "release-signing")
        login, = [s for s in job["steps"] if s.get("uses", "").startswith("azure/login@")]
        self.assertEqual(login["env"]["AZURE_CORE_OUTPUT"], "none")
        for key in ("client-id", "tenant-id", "subscription-id"):
            secret = "AZURE_" + key.upper().replace("-", "_")
            self.assert_secret(login["with"], key, secret)
        package, = [s for s in job["steps"] if "packaging/windows/package.ps1" in s.get("run", "")]
        for name in (
            "AZURE_SIGNING_ENDPOINT", "AZURE_SIGNING_ACCOUNT",
            "AZURE_SIGNING_PROFILE", "WINDOWS_SIGNER_SUBJECT",
        ):
            self.assert_secret(package["env"], name)

    def test_windows_signing_token_is_cached_immediately_after_login(self):
        steps = jobs("release-candidate.yml")["windows-signed"]["steps"]
        login, = [i for i, step in enumerate(steps) if step.get("uses", "").startswith("azure/login@")]
        token = steps[login + 1]
        self.assertNotIn("if", token)
        self.assertFalse(token.get("continue-on-error", False))
        self.assertEqual(token["run"].splitlines()[0].split(), [
            "az", "account", "get-access-token", "--scope",
            "https://codesigning.azure.net/.default", "--output", "none", "2>$null",
        ])

    def test_mac_precheck_and_signing(self):
        job = jobs("release-candidate.yml")["macos-signed"]
        self.assertEqual(job["environment"], "release-signing")
        steps = [s for s in job["steps"] if "APPLE_CERTIFICATE_P12" in s.get("run", "")]
        self.assertEqual(len(steps), 2)
        for step in steps:
            for name in (
                "APPLE_CERTIFICATE_P12", "APPLE_CERTIFICATE_PASSWORD", "APPLE_APP_PASSWORD",
                "APPLE_ID", "APPLE_TEAM_ID", "APPLE_SIGNING_IDENTITY",
            ):
                self.assert_secret(step["env"], name)

    def test_tap_dispatch_and_verification(self):
        release = jobs("public-release.yml")
        self.assertEqual(
            release["draft"]["if"],
            "github.repository == 'spacesuitdev/spacesuit' && github.ref == 'refs/heads/main' "
            "&& !github.event.repository.private",
        )
        job = release["publish"]
        self.assertEqual(job["environment"]["name"], "release-publication")
        tokens = [s["with"] for s in job["steps"]
                  if s.get("uses", "").startswith("actions/create-github-app-token@")]
        self.assertEqual([t["permission-actions"] for t in tokens], ["write", "read"])
        for token in tokens:
            self.assertEqual(token["owner"], "spacesuitdev")
            self.assertEqual(token["repositories"], "homebrew-spacesuit")
            self.assertEqual(token["permission-contents"], "read")
            self.assert_secret(token, "client-id", "TAP_APP_CLIENT_ID")
            self.assert_secret(token, "private-key", "TAP_APP_PRIVATE_KEY")


if __name__ == "__main__":
    unittest.main()
