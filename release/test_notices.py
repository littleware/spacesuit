"""TC-SEC-PLATFORM-009: native packages require complete attributions."""
from contextlib import redirect_stderr
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import notices


WARNING = b"failed to validate all files specified in clarification for crate example 1.0: "
UNAVAILABLE = WARNING + b"failed to send request: http status: 503\x1b[0m\r\n"
COMPLETE = b"License text with attribution\n"


class NoticeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.destination = Path(temp.name) / "THIRD_PARTY_NOTICES.txt"
        self.sleep = self.enterContext(patch("notices.time.sleep"))
        self.enterContext(redirect_stderr(io.StringIO()))

    def generate(self, *responses):
        attempts = iter(responses)

        def run(args, **kwargs):
            self.assertFalse(self.destination.exists())
            self.assertIn("--locked", args)
            self.assertIn("--fail", args)
            status, log, content = next(attempts)
            if content is not None:
                args[args.index("--output-file") + 1].write_bytes(content)
            return subprocess.CompletedProcess(args, status, stderr=log)

        with patch("notices.subprocess.run", side_effect=run):
            notices.generate("cargo-about", self.destination)

    def test_only_complete_attempt_reaches_package(self):
        self.generate((0, UNAVAILABLE, b"<copyright holders>"), (0, UNAVAILABLE, b"partial"),
                      (0, b"", COMPLETE))
        self.assertEqual([call.args[0] for call in self.sleep.call_args_list], [5, 15])
        self.assertEqual(self.destination.read_bytes(), COMPLETE)

    def test_unavailable_license_exhausts_retries_without_packaging(self):
        with self.assertRaisesRegex(ValueError, "verification failed"):
            self.generate(*[(0, UNAVAILABLE, COMPLETE)] * 3)
        self.assertEqual(self.sleep.call_count, 2)
        self.assertFalse(self.destination.exists())

    def test_retryable_statuses_can_recover(self):
        for status in (429, 500, 502, 503, 504):
            with self.subTest(status=status):
                log = WARNING + f"failed to send request: http status: {status}\n".encode()
                self.generate((0, log, b"partial"), (0, b"", COMPLETE))
                self.assertEqual(self.destination.read_bytes(), COMPLETE)
                self.destination.unlink()

    def test_unusable_attribution_or_tool_error_stops_immediately(self):
        for response in [(0, b"", b"  "), (0, b"", b"<copyright holders>"),
                         (0, UNAVAILABLE + WARNING + b"checksum mismatch", COMPLETE),
                         (0, WARNING + b"failed to send request: http status: 404", COMPLETE),
                         (1, UNAVAILABLE, COMPLETE)]:
            with self.subTest(response=response), self.assertRaises(ValueError):
                self.generate(response)
            self.sleep.assert_not_called()
            self.assertFalse(self.destination.exists())

    def test_missing_output_cannot_reuse_the_previous_attempt(self):
        with self.assertRaises(FileNotFoundError):
            self.generate((0, UNAVAILABLE, COMPLETE), (0, b"", None))
        self.assertFalse(self.destination.exists())
