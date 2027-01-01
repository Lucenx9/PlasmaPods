"""Public version command and release safety checks, using a throwaway manifest."""
import json
import re
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

if not __debug__:
    raise SystemExit("Run these tests with Python assertions enabled")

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

# Partial uploads and high-severity alerts must fail even when CodeQL itself succeeds.
with tempfile.TemporaryDirectory() as tmp:
    def report(language, score):
        rule = {"id": "test", "properties": {"security-severity": score}}
        data = {"tool": {"driver": {}, "extensions": [{"rules": [rule]}]},
                "results": [{"ruleId": "test"}]}
        Path(tmp, language + ".sarif").write_text(json.dumps({"runs": [data]}))

    def scan(ok, *args):
        result = subprocess.run(["scripts/check-sarif", tmp, *args], capture_output=True, text=True)
        assert result.returncode == (0 if ok else 1), result

    def check_scan_group(group, *languages):
        for language in languages:
            report(language, "6.9")
        scan(True, "--group", group)
        scan(False)
        for language in languages:
            Path(tmp, language + ".sarif").unlink()
            scan(False, "--group", group)
            report(language, "7.0")
            scan(False, "--group", group)
            report(language, "6.9")
            scan(True, "--group", group)
        for language in languages:
            Path(tmp, language + ".sarif").unlink()

    check_scan_group("scripts", "actions", "python")
    check_scan_group("rust", "rust")

    report("actions", "1.0")
    report("python", "6.9")
    scan(False)
    report("rust", "7.0")
    scan(False)
    report("rust", "0")
    scan(True)
print("CodeQL completeness and severity guards passed")

# One CodeQL job is always skipped. A plain event filter inherits Actions' implicit
# success() for the entire dependency chain, even after the gate itself passes.
workflow = Path(".github/workflows/check.yml").read_text()
release = workflow.split("\n  release:\n", 1)[1].split("\n\n", 1)[0]
guard = "needs.gate.result == 'success' && !cancelled() &&"
assert re.search(r"^    if:\s*(?:>-\s*)?" + re.escape(guard), release, re.MULTILINE), (
    "Release must evaluate the gate explicitly when one CodeQL job is skipped"
)

# Existing x86-64 updaters reject the entire list if any line names another architecture.
def promoted_tag(path, machine):
    releases = Path(path).read_bytes()
    if not releases:
        return None
    entry = rb"[0-9a-f]{64}  (v[0-9]+\.[0-9]+\.[0-9]+(?:-beta\.[0-9]+)?)/plasmapods-linux-" + machine + rb"\.tar\.gz\n"
    match = re.fullmatch(entry, releases)
    assert match, f"Invalid {path}"
    return match[1]


x86 = promoted_tag("packaging/releases.sha256", b"x86_64")
arm = promoted_tag("packaging/aarch64/releases.sha256", b"aarch64")
assert arm is None or arm == x86, "The ARM64 release must match the x86-64 release"
print("Promoted release list format passed")

# A button that sends a command needs the press guard. CommandButton and SettingsButton have it built in.
ui = Path("plasmoid/contents/ui")
# The preferences button just navigates within the panel.
# PanelButton guards middle-clicks with middleGuard and left-clicks only toggle the popup; StoreSetup does not act on a pair.
raw = r"^( *)(?:(?:component )?\w+: )?(?:IconButton|QQC\.\w*(?:Button|CheckBox|Switch))\s*\{(?=([^\n]+\}[ \t]*$|\n.*?^\1\}))"
unguarded = set()
for path in set(ui.glob("*.qml")) - {ui / "PanelButton.qml", ui / "StoreSetup.qml"}:
    text = re.sub(r"[ \t]*(?<!:)//.*", "", path.read_text())
    for button in re.finditer(raw, text, re.M | re.S):
        match = re.search(r'\bobjectName: "(\w+)"', button[2], re.M)
        name = match[1] if match else "unnamed button"
        if "PairPressGuard {" not in button[2] and (path.name, name) != ("Panel.qml", "preferences"):
            unguarded.add(f"{path.name}: {name}")
assert not unguarded, f"Use CommandButton or add a PairPressGuard: {sorted(unguarded)}"
print("Press guards passed")

# The standard session bus can start the services installed on the computer, such as the user's KWallet.
# distro.sh runs in an empty container without tests/session.conf, and this file holds the pattern.
session_arg = re.compile(r"""dbus-run-session(?:["'],\s*f?["']|["']?[ \t]+["']?)([-\w./=${}]+)""")
default_daemon = re.compile(r"dbus-daemon\b.{0,80}--session\b", re.S)


# BlueZ adds its simulated activation directory to session.conf. The other
# Python runners change into tests/ before starting their private session.
session_options = {
    "tests/bluez.py": "--config-file={config}",
    "tests/resources.py": "--config-file=session.conf",
    "tests/autoswitch.py": "--config-file=session.conf",
    "scripts/mic-check": "dbus-daemon",  # Two adjacent names in the required tools array.
}


def unsafe_bus(path, text):
    text = text.replace("\\\n", "")
    allowed = {"--config-file=tests/session.conf", session_options.get(path)}
    return default_daemon.search(text) or any(arg not in allowed for arg in session_arg.findall(text))


def unsafe_buses():
    files = (path for folder in ("src", "tests", "scripts") for path in Path(folder).rglob("*"))
    return [str(path) for path in files
            if path.is_file() and path.suffix != ".pyc" and path.name not in ("distro.sh", "repository.py")
            and unsafe_bus(str(path), path.read_text())]


for command in ['exec "dbus-run-session" -- bash', 'dbus-run-session\tbash', 'dbus-run-session bash',
                'exec dbus-run-session \\\n    -- bash',
                'exec "dbus-run-session" \\\n    --config-file=/tmp/other.conf -- bash',
                '["dbus-run-session", "--config-file=/tmp/other.conf", "bash"]']:
    assert unsafe_bus("tests/example", command), command
unsafe = unsafe_buses()
assert not unsafe, f"Pass tests/session.conf to these buses: {unsafe}"
print("Private bus configuration passed")
