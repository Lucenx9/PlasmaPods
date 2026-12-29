"""Exercise the installed updater's retry budget without network access or real delays."""
from pathlib import Path
import json
import os
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

script = sys.argv.pop(1)
updater = runpy.run_path(script)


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

    def test_architecture_specific_updates(self):
        for machine, prefix, other in [("aarch64", "aarch64/", "x86_64"), ("x86_64", "", "aarch64")]:
            with self.subTest(machine=machine), patch("os.uname") as uname, tempfile.TemporaryDirectory() as tmp:
                uname.return_value.machine = machine
                uname.return_value.sysname = "Linux"
                client = runpy.run_path(script)
                tag, digest = "v1.2.3", "f" * 64
                line = f"{digest}  {tag}/plasmapods-linux-{machine}.tar.gz"
                Path(tmp, "releases").write_text(line + "\n")
                urls = []
                with patch.dict(client["verified_list"].__globals__, {"download": lambda url, *_: urls.append(url)}), \
                        patch("subprocess.run"):
                    lines = client["verified_list"](Path(tmp), "key")
                self.assertEqual(urls, [
                    f"https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/packaging/{prefix}releases.sha256",
                    f"https://plasmapods.github.io/packages/{prefix}releases.sha256.sig",
                ])
                self.assertEqual(client["latest"]("v1.0.0", lines), (tag, digest))
                with self.assertRaises(ValueError):
                    client["latest"]("v1.0.0", [line.replace(machine, other)])

    def test_unsupported_hosts_stop_before_downloading(self):
        for system, machine, bits in [("Linux", "armv7l", 32), ("Linux", "aarch64", 32),
                                      ("Linux", "riscv64", 64), ("Darwin", "aarch64", 64)]:
            with self.subTest(system=system, machine=machine, bits=bits), patch("os.uname") as uname, \
                    patch("sys.maxsize", 2**(bits - 1) - 1), patch("subprocess.run") as run:
                uname.return_value.sysname = system
                uname.return_value.machine = machine
                with self.assertRaisesRegex(SystemExit, "requires Linux"):
                    runpy.run_path(script, run_name="__main__")
                run.assert_not_called()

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

    def notify_with(self, preferences):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "plasmoid").mkdir()
            (root / "plasmoid/metadata.json").write_text(json.dumps({
                "KPlugin": {"Id": "io.github.Lucenx9.PlasmaPods", "Version": "1.2.3"}
            }))
            config = root / "config/plasmapods"
            config.mkdir(parents=True)
            (config / "preferences.json").write_text(preferences)
            calls = []
            old = os.getcwd()
            os.chdir(root)
            try:
                env = {"XDG_CONFIG_HOME": str(root / "config"),
                       "XDG_DATA_HOME": str(root / "data"), "LANGUAGE": "en"}
                with patch.dict(os.environ, env), \
                        patch("shutil.which", return_value="/usr/bin/notify-send"), \
                        patch("subprocess.run", side_effect=lambda command, **kw: calls.append(command)):
                    updater["notify"]()
            finally:
                os.chdir(old)
            return calls

    def test_notify_accepts_legacy_preferences(self):
        calls = self.notify_with("[true,false]")
        self.assertEqual(len(calls), 1)
        self.assertIn("PlasmaPods updated to 1.2.3", calls[0])
        calls = self.notify_with('{"language":2}')
        self.assertIn("PlasmaPods aggiornato alla versione 1.2.3", calls[0])


unittest.main()
