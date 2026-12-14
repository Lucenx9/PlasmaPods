"""Run with python3 tests/autoswitch.py. Only the private policy manager is used."""
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

KEY = "bluetooth.autoswitch-to-headset-profile"
GUARD = Path(__file__).resolve().parents[1] / "src/microphone/autoswitch.sh"


def setting(*args):
    return sp.check_output(["wpctl", "settings", KEY, *args], text=True, stderr=sp.DEVNULL).strip()


def expect(value):
    for _ in range(60):
        try:
            if setting().split()[1] == value:
                return
        except (sp.CalledProcessError, IndexError):
            pass
        time.sleep(0.05)
    raise AssertionError(f"Expected {value}, got {setting()}")


def arm(guard):
    assert guard.stdout.readline() == b"locked\n"
    guard.stdin.write(b"pause\n")
    guard.stdin.flush()
    assert guard.stdout.readline() == b"ready\n"


def exercise():
    expect("true")
    with sp.Popen(["sh", GUARD], stdin=sp.PIPE, stdout=sp.PIPE) as guard:
        assert guard.stdout.readline() == b"locked\n"
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    expect("true")
    with sp.Popen(["sh", GUARD], stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.DEVNULL) as guard:
        arm(guard)
        expect("false")
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    expect("true")

    # A parent killed without running its cleanup still closes the control pipe.
    with sp.Popen([sys.executable, "-c", """
import subprocess, sys
from autoswitch import arm
guard = subprocess.Popen(["sh", sys.argv[1]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
arm(guard)
print("ready", flush=True)
guard.wait()
""", GUARD], stdout=sp.PIPE) as parent:
        assert parent.stdout.readline() == b"ready\n"
        expect("false")
        parent.kill()
        parent.wait(timeout=5)
        expect("true")

    # A preference saved by the user during HD must survive restoration.
    with sp.Popen(["sh", GUARD], stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.DEVNULL) as guard:
        arm(guard)
        sp.run(["wpctl", "settings", "--save", KEY, "false"], check=True,
               stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        assert "Saved: false" in setting()
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    expect("false")
    with sp.Popen(["sh", GUARD], stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.DEVNULL) as guard:
        arm(guard)
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    expect("false")
    print("WirePlumber restored after stop and parent crash, existing opt-out preserved")


def isolated():
    os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = os.environ["DBUS_SESSION_BUS_ADDRESS"]
    with sp.Popen(["pipewire"], stderr=sp.DEVNULL) as pw:
        try:
            for _ in range(50):
                if Path(os.environ["PIPEWIRE_RUNTIME_DIR"], "pipewire-0").is_socket():
                    break
                time.sleep(0.05)
            with sp.Popen(["wireplumber", "-p", "policy"], stderr=sp.DEVNULL) as manager:
                try:
                    exercise()
                finally:
                    manager.terminate()
        finally:
            pw.terminate()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(HOME=tmp, XDG_RUNTIME_DIR=tmp, XDG_CONFIG_HOME=tmp, XDG_STATE_HOME=tmp,
                   PIPEWIRE_RUNTIME_DIR=tmp, PIPEWIRE_REMOTE="pipewire-0", LC_ALL="C", PIPEWIRE_DEBUG="0",
                   PATH=os.environ["PATH"])
        sp.run(["dbus-run-session", "--", sys.executable, "-B", "-c",
                "from autoswitch import isolated; isolated()"], env=env,
               cwd=Path(__file__).parent, check=True, timeout=25)
