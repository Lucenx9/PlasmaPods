"""Exercise the installed updater's retry budget without network access or real delays."""
from pathlib import Path
import runpy
import subprocess
import sys
import unittest
from unittest.mock import patch

updater = runpy.run_path(sys.argv.pop(1))


class UpdateTests(unittest.TestCase):
    def run_checks(self, results, url="https://example.invalid"):
        def curl(command, **kwargs):
            self.assertEqual(command[0], "curl")
            code, status = next(results)
            return subprocess.CompletedProcess(command, code, stdout=status)

        def check():
            updater["download"](url, Path("unused"), 128)

        with patch("subprocess.run", side_effect=curl), patch("time.sleep") as sleep, \
                patch.dict(updater["main"].__globals__, {"report": self.states.append, "update": check}):
            self.sleep = sleep
            updater["main"]()

    def setUp(self):
        self.states = []

    def test_temporary_errors(self):
        self.run_checks(iter([(6, "000"), (28, "000"), (22, "503"), (0, "200")]))
        self.assertEqual(self.sleep.call_count, 3)

    def test_signature_not_published(self):
        self.run_checks(iter([(22, "404"), (0, "200")]), "https://example.invalid/releases.sha256.sig")
        self.sleep.assert_called_once_with(300)

    def test_mismatched_release_signature(self):
        with patch.dict(updater["verified_list"].__globals__, {"download": lambda *args: None}), \
                patch("subprocess.run", side_effect=subprocess.CalledProcessError(1, ["gpgv"])):
            with self.assertRaises(updater["TemporaryFailure"]):
                updater["verified_list"](Path("unused"), "test-key")

    def test_retry_limit(self):
        with self.assertRaises(updater["TemporaryFailure"]):
            self.run_checks(iter([(22, "429")] * 4))
        self.assertEqual([call.args[0] for call in self.sleep.call_args_list], [300, 900, 3600])
        self.assertEqual(self.states, ["checking", "retry"] * 3 + ["checking"])

    def test_permanent_failure(self):
        for result in [(60, "000"), (22, "404"), (63, "200")]:
            with self.assertRaises(subprocess.CalledProcessError):
                self.run_checks(iter([result]))
            self.sleep.assert_not_called()


unittest.main()
