"""WP-017 local source replacement checks with real Git histories."""

import contextlib
import io
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check_local_upgrade as guard


def isolated_git():
    """Keep Git commands in each temporary repository, independent of the calling shell."""
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    return patch.dict(os.environ, env, clear=True)


class UpgradeTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.enterContext(patch.object(guard, "ROOT", self.root))
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.enterContext(isolated_git())
        guard.git("init", "-q", "-b", "main")
        guard.git("config", "user.name", "Test")
        guard.git("config", "user.email", "test@example.invalid")
        guard.git("config", "commit.gpgSign", "false")
        guard.git("remote", "add", "origin", ".")
        self.base = self.commit("base")
        guard.git("switch", "-q", "-c", "installed")
        self.installed = self.commit("fix")
        guard.git("switch", "-q", "main")

    def commit(self, body):
        (self.root / "file").write_text(body)
        guard.git("add", "file")
        guard.git("commit", "-qm", body)
        return guard.git("rev-parse", "HEAD")

    def test_ancestor_and_equivalent_squash(self):
        guard.git("merge", "--squash", "installed")
        guard.git("commit", "-qm", "upstream")
        self.assertTrue(guard.check(guard.candidate(), {"cli": self.base, "hub": self.installed[:12]}))

    def test_missing_and_conflicting_fix_need_review_without_checkout_changes(self):
        for head in (self.base, self.commit("different")):
            self.assertFalse(guard.check(head, {"cli": head, "controller": self.installed}))
        self.assertEqual(guard.git("status", "--porcelain"), "")
        self.assertEqual((self.root / "file").read_text(), "different")

    def test_require_clean_current_main_and_known_history(self):
        (self.root / "extra").touch()
        with self.assertRaises(ValueError):
            guard.candidate()
        (self.root / "extra").unlink()
        guard.git("switch", "-q", "installed")
        with self.assertRaises(ValueError):
            guard.candidate()
        for invalid in ("", "0" * 40, "abc", "f" * 40):
            with self.assertRaises(ValueError):
                guard.check(self.base, {"cli": invalid})

    def test_discover_cli_and_distinct_image_revisions(self):
        outputs = [f"spacesuit revision={self.base}", "\n".join(guard.SERVICES[:2]),
                   "id1 controller:local-" + self.installed[:12], "",
                   "id2 hub:release", self.base]
        with patch.object(guard, "run", side_effect=outputs):
            self.assertEqual(guard.installed(), {
                "cli": self.base, guard.SERVICES[0]: self.installed[:12], guard.SERVICES[1]: self.base,
            })

    def test_ambiguous_build_identity_stops_the_check(self):
        with patch.object(guard, "run", return_value=f"build=dev-dirty revision={self.base}"):
            with self.assertRaises(ValueError):
                guard.installed()
        with patch.object(guard, "run", side_effect=[
            f"revision={self.base}", guard.SERVICES[0], "id image:local-" + self.base[:12], self.installed
        ]):
            with self.assertRaises(ValueError):
                guard.installed()


if __name__ == "__main__":
    unittest.main()
