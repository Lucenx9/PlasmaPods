"""Public version command and release safety checks, using a throwaway manifest."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

script = Path("scripts/version").resolve()
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / "plasmoid").mkdir()
    for path in ["Cargo.toml", "Cargo.lock", "plasmoid/metadata.json"]:
        shutil.copy(path, root / path)
    version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]

    def invoke(*args, ok=True):
        result = subprocess.run([script, *args], cwd=tmp, capture_output=True, text=True)
        assert result.returncode == (0 if ok else 1), result
        return result.stdout.strip()

    assert invoke("check", "v" + version) == version
    invoke("check", "v999.999.999", ok=False)
    invoke("set", "bad/../../tag", ok=False)
    invoke("set", "1.2.3-beta.1")
    assert invoke("check", "v1.2.3-beta.1") == "1.2.3-beta.1"
    metadata = root / "plasmoid/metadata.json"
    assert json.loads(metadata.read_text())["KPlugin"]["Version"] == "1.2.3-beta.1"
    metadata.write_text(metadata.read_text().replace("1.2.3-beta.1", "1.2.4"))
    invoke("check", ok=False)
print("Synchronized version and tag guards passed")
