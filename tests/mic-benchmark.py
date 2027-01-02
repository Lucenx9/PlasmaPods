"""No audio server. Only a synthetic pw-record is on the child's PATH."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

BENCH = Path(__file__).resolve().parents[1] / "scripts/mic-benchmark"
STUB = r'''#!{python}
import array, sys, time
assert "--target=PlasmaPods_HD" in sys.argv
assert "node.dont-fallback = true" in " ".join(sys.argv)
silent = bytes(960)
tone = array.array("h", [16384, -16384] * 240).tobytes()
time.sleep(0.05)
sys.stdout.buffer.write(silent * 2 + tone + silent * 3 + tone * 992 + silent * 4)
'''


class Benchmark(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.reader = self.root / "pw-record"
        self.reader.write_text(STUB.format(python=sys.executable))
        self.reader.chmod(0o700)

    def invoke(self, *args, language="en"):
        return subprocess.run([sys.executable, BENCH, *args], env={"PATH": str(self.root), "LANGUAGE": language},
                              capture_output=True, timeout=5)

    def test_quiet_windows_and_comparison(self):
        run = self.invoke("--source", "PlasmaPods_HD")
        self.assertEqual(run.returncode, 0, run.stderr)
        result = json.loads(run.stdout)
        self.assertGreaterEqual(result.pop("first_signal_ms"), 50)
        self.assertEqual(result, dict(quiet_ms=70, longest_quiet_ms=40, clipped_samples=0))
        baseline = self.root / "before"
        baseline.write_bytes(run.stdout)
        after = self.root / "after"
        self.reader.write_text(STUB.format(python=sys.executable).replace("silent * 2", "silent * 250"))
        late = self.invoke("--source", "PlasmaPods_HD")
        self.assertEqual(late.returncode, 0, late.stderr)
        after.write_text(json.dumps(dict(json.loads(late.stdout), serial="private")))
        diff = self.invoke("--compare", baseline, after, language="it")
        change = json.loads(diff.stdout)
        self.assertIsInstance(change.pop("first_signal_ms"), int)
        self.assertEqual(change, dict(quiet_ms=0, longest_quiet_ms=0, clipped_samples=0))

    def test_reject_default_silence_and_truncation(self):
        self.assertIn(b"segnale", self.invoke("--help", language="it").stdout)
        invalid = self.invoke("--source", "default", language="it_IT.UTF-8")
        self.assertNotEqual(invalid.returncode, 0)
        self.assertIn(b"nome del nodo", invalid.stderr)
        for data in ("bytes(960000)", "tone * 10"):
            self.reader.write_text(STUB.split("sys.stdout")[0].format(python=sys.executable)
                                   + f"sys.stdout.buffer.write({data})\n")
            run = self.invoke("--source", "PlasmaPods_HD")
            self.assertNotEqual(run.returncode, 0)
            self.assertEqual(run.stdout, b"")


if __name__ == "__main__":
    unittest.main()
