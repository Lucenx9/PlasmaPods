"""Run with python3 tests/autoswitch.py. Only the private policy manager is used."""
from contextlib import contextmanager
import json
import os
import shutil
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

if not __debug__:
    raise SystemExit("Run these tests with Python assertions enabled")

KEY = "bluetooth.autoswitch-to-headset-profile"
GUARD = Path(__file__).resolve().parents[1] / "src/microphone/autoswitch.sh"


def setting():
    return sp.check_output(["wpctl", "settings", KEY], text=True, stderr=sp.DEVNULL).strip()


def expect(value):
    for _ in range(60):
        try:
            if setting().split()[1] == value:
                return
        except (sp.CalledProcessError, IndexError):
            pass
        time.sleep(0.05)
    raise AssertionError(f"Expected {value}, got {setting()}")


def protected_session():
    return sp.Popen([os.environ["POLICY_TEST"], "--ignored", "--exact", "--nocapture",
                     "microphone::autoswitch::private_policy"], stdin=sp.PIPE, stdout=sp.PIPE)


def ready(parent):
    for line in parent.stdout:
        if b"policy ready" in line:
            return
    raise AssertionError("HD session did not acquire the policy")


def stub_manager(folder, version, real=None, after=""):
    # Answer the version query and pass anything else to the real manager.
    stub = Path(folder, "wireplumber")
    run = f'exec "{real}" "$@"' if real else "exit 2"
    stub.write_text(f"""#!/bin/sh
[ "${{1:-}}" = --version ] || {run}
echo "Compiled with libwireplumber {version}"
echo "Linked with libwireplumber {version}"
{after}
""")
    stub.chmod(0o700)


def released_manager(version, pauses, after="", initial="true"):
    # Releases up to 0.5.21 can crash when the pause removes autoswitch hooks
    # while one of their events is queued (upstream 7e1a888, 40f4423).
    with tempfile.TemporaryDirectory() as tmp:
        stub = Path(tmp, "wpctl")
        stub.write_text("""#!/bin/sh
set -eu
if [ -n "${3:-}" ]; then echo "$3" >> writes; echo "$3" > value; fi
echo "Value: $(cat value)"
""")
        stub.chmod(0o700)
        Path(tmp, "value").write_text(initial)
        stub_manager(tmp, version, after=after)
        env = dict(PATH=tmp + os.pathsep + os.environ["PATH"], XDG_RUNTIME_DIR=tmp)
        result = sp.run(["sh", GUARD], input="pause\n", capture_output=True, text=True,
                        env=env, cwd=tmp, timeout=5)
        writes = Path(tmp, "writes")
        if initial == "false":
            assert (result.returncode, result.stdout) == (0, "ready\n"), result
            assert not writes.exists()
        elif pauses:
            assert (result.returncode, result.stdout) == (0, "locked\nready\n"), result
            assert writes.read_text() == "false\ntrue\n"
        else:
            assert (result.returncode, result.stdout) == (1, ""), result
            assert not writes.exists()


def interrupted_policy(after_failure):
    # wpctl can report a missing key or failed update and still exit zero.
    with tempfile.TemporaryDirectory() as tmp:
        stub = Path(tmp, "wpctl")
        stub.write_text("""#!/bin/sh
set -eu
case "${3:-}" in
    false|true)
        if [ -e "retry-$3" ]; then
            echo "$3" > value
        else
            touch "retry-$3"
            if [ "$3" = true ]; then echo "$AFTER_FAILURE" > value; fi
            echo "Failed to set setting '$2' to: $3"
        fi ;;
    *)
        if [ -e retry-false ] && [ ! -e missing ]; then
            touch missing
            echo "Setting '$2' not found"
        elif [ -e retry-true ] && [ ! -e interrupted ]; then
            # The first read before retrying the restore cannot reach PipeWire.
            touch interrupted
            exit 2
        else
            echo "Value: $(cat value)"
        fi ;;
esac
""")
        stub.chmod(0o700)
        value = Path(tmp, "value")
        value.write_text("true")
        stub_manager(tmp, "0.5.22")
        env = dict(PATH=tmp + os.pathsep + os.environ["PATH"], XDG_RUNTIME_DIR=tmp,
                   AFTER_FAILURE=after_failure)
        result = sp.check_output(["sh", GUARD], input="pause\n", text=True, env=env, cwd=tmp, timeout=5)
        assert result == "locked\nready\n"
        assert value.read_text().strip() == ("true" if after_failure == "false" else after_failure)


def failed_policy_write(write, applied=False, reads=0, shell=("sh",)):
    # A timed-out wpctl can exit nonzero before or after the change applies.
    # Three failed reads in a row exhaust one lookup.
    with tempfile.TemporaryDirectory() as tmp:
        stub = Path(tmp, "wpctl")
        stub.write_text("""#!/bin/sh
set -eu
if [ -z "${3:-}" ]; then
    echo read >>log
    if [ -e failed ] && [ -s reads ]; then
        read -r left <reads
        if [ "$left" -gt 0 ]; then echo $((left - 1)) >reads; exit 2; fi
    fi
    echo "Value: $(cat value)"
    # After confirming the pause, the next read starts the restore.
    if [ "$WRITE" = none ] && [ -e writes ]; then touch failed; fi
    exit
fi
echo "$3" >>log
echo "$3" >>writes
if [ "$3" = "$WRITE" ] && [ ! -e failed ]; then
    touch failed
    if [ "$APPLIED" = 1 ]; then echo "$3" >value; fi
    exit 2
fi
echo "$3" >value
""")
        stub.chmod(0o700)
        value = Path(tmp, "value")
        value.write_text("true")
        Path(tmp, "reads").write_text(f"{reads}\n")
        stub_manager(tmp, "0.5.22")
        env = dict(PATH=tmp + os.pathsep + os.environ["PATH"], XDG_RUNTIME_DIR=tmp,
                   WRITE=write, APPLIED=str(int(applied)))
        result = sp.run([*shell, GUARD], input="pause\n", capture_output=True, text=True,
                        env=env, cwd=tmp, timeout=5)
        case = (*shell, write, applied, reads)
        assert value.read_text().strip() == "true", (case, "autoswitch stayed off")
        writes = Path(tmp, "writes").read_text().split()
        # HD can stop while the pause is failing, so only the restore retries.
        paused = write != "false"
        assert result.stdout == ("locked\nready\n" if paused else "locked\n"), (case, result)
        assert writes.count("false") == 1, (case, writes)
        # Any further read could delay the pause until after HD has stopped.
        log = Path(tmp, "log").read_text().split()
        assert log[:3] == ["read", "read", "false"], (case, log)
        if write == "true":
            assert writes.count("true") == (1 if applied else 2), (case, writes)


def startup_timeout():
    with sp.Popen([os.environ["POLICY_TEST"], "--ignored", "--exact", "--nocapture",
                   "microphone::pipewire::tests::microphone_gap::no_audio_at_startup"],
                  stderr=sp.PIPE) as client:
        expect("false")
        # Three first-block deadlines and two STOP settling intervals, plus setup.
        _, log = client.communicate(timeout=15)
        assert client.returncode == 0, log
        assert log.count(b"HD microphone startup:") == 3, log
    expect("true")
    print("WirePlumber restored after HD startup timeout")


def exercise():
    expect("true")
    with sp.Popen(["sh", GUARD], stdin=sp.PIPE, stdout=sp.PIPE) as guard:
        assert guard.stdout.readline() == b"locked\n"
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    expect("true")
    # WirePlumber builds can expose the address on the card only. The
    # loopback still carries the selected pair in its full node name.
    for identity in [{"api.bluez5.address": "AA:11:22:33:44:55"},
                     {"node.name": "bluez_input.AA:11:22:33:44:55"}]:
        source = {"properties": {"bluez5.loopback": "true", **identity}}
        (Path.home() / "sources.json").write_text(json.dumps([source]))
        with protected_session() as guard:
            ready(guard)
            expect("false")
            guard.stdin.close()
            assert guard.wait(timeout=5) == 0
        expect("true")

    if "PLASMAPODS_MIC_LAB" in os.environ:
        startup_timeout()

    # On a case reconnect A2DP can be ready before this pair’s loopback.
    sources = Path.home() / "sources.json"
    sources.write_text(json.dumps([{"properties": {
        "api.bluez5.address": "AA:11:22:33:44:66", "bluez5.loopback": "true"
    }}]))
    with protected_session() as guard:
        time.sleep(2.7)
        expect("true")
        # Publish a complete snapshot while the guard polls the source list.
        snapshot = sources.with_suffix(".tmp")
        snapshot.write_text(json.dumps([{"properties": {
            "node.name": "bluez_input.AA:11:22:33:44:55", "bluez5.loopback": "true"
        }}]))
        snapshot.replace(sources)
        ready(guard)
        expect("false")
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    expect("true")

    # Closing both pipes while the setting is being changed must not let
    # SIGPIPE skip the EXIT trap when the helper acknowledges readiness.
    with sp.Popen(["sh", GUARD], stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.DEVNULL) as guard:
        assert guard.stdout.readline() == b"locked\n"
        guard.stdout.close()
        guard.stdin.write(b"pause\n")
        guard.stdin.close()
        guard.wait(timeout=5)
    expect("true")

    # A parent killed without running its cleanup still closes the control pipe.
    with protected_session() as parent:
        ready(parent)
        expect("false")
        parent.kill()
        parent.wait(timeout=5)
        expect("true")

    # A preference saved by the user during HD must survive restoration.
    with protected_session() as guard:
        ready(guard)
        sp.run(["wpctl", "settings", "--save", KEY, "false"], check=True,
               stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        assert "Saved: false" in setting()
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    expect("false")
    # WirePlumber does not create a loopback while autoswitch is disabled.
    sources.write_text("[]")
    started = time.monotonic()
    with protected_session() as guard:
        ready(guard)
        guard.stdin.close()
        assert guard.wait(timeout=5) == 0
    assert time.monotonic() - started < 2.0
    expect("false")
    print("WirePlumber restored after stop and parent crash, existing opt-out preserved")


@contextmanager
def policy_manager():
    with sp.Popen(["wireplumber", "-p", "policy"], stderr=sp.DEVNULL) as manager:
        try:
            expect("true")
            yield manager
        finally:
            if manager.poll() is None:
                manager.terminate()
            manager.wait(timeout=5)


def restart_with_policy_held():
    source = {"properties": {"bluez5.loopback": "true", "api.bluez5.address": "AA:11:22:33:44:55"}}
    (Path.home() / "sources.json").write_text(json.dumps([source]))
    with policy_manager() as first, protected_session() as guard:
        ready(guard)
        expect("false")
        first.terminate()
        first.wait(timeout=5)
        with policy_manager():
            guard.stdin.close()
            assert guard.wait(timeout=5) == 0
            expect("true")
            with protected_session() as next_guard:
                ready(next_guard)
                expect("false")
                next_guard.stdin.close()
                assert next_guard.wait(timeout=5) == 0
            expect("true")
            print("Replacement WirePlumber accepted and restored a new policy guard")
            exercise()


def isolated():
    os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = os.environ["DBUS_SESSION_BUS_ADDRESS"]
    with sp.Popen(["pipewire"], stderr=sp.DEVNULL) as pw:
        try:
            for _ in range(50):
                if Path(os.environ["PIPEWIRE_REMOTE"]).is_socket():
                    break
                time.sleep(0.05)
            else:
                raise TimeoutError("Private PipeWire socket did not appear")
            restart_with_policy_held()
        finally:
            pw.terminate()


if __name__ == "__main__":
    for version, pauses in [("0.5.19", False), ("0.5.21", False), ("", False),
                            ("unknown", False), ("0.5.22", True), ("0.6.0", True)]:
        released_manager(version, pauses)
    # A failed or hung probe is not evidence of a fixed manager.
    released_manager("0.5.22", False, "exit 2")
    released_manager("0.5.22", False, "exec sleep 10")
    # An existing opt-out needs no write, so any version can use it.
    released_manager("0.5.21", False, initial="false")
    interrupted_policy("false")
    interrupted_policy("false (Saved: false)")
    # sh is dash on Debian and Bash on Fedora, Arch and openSUSE.
    for shell in [("sh",), ("bash", "--posix")]:
        for write in ["false", "true"]:
            failed_policy_write(write, shell=shell)
            failed_policy_write(write, applied=True, shell=shell)
            failed_policy_write(write, reads=3, shell=shell)
            failed_policy_write(write, applied=True, reads=3, shell=shell)
        failed_policy_write("none", reads=3, shell=shell)
    build = sp.check_output(["cargo", "test", "--locked", "--bin", "plasmapods",
                             "--no-run", "--message-format=json-render-diagnostics"],
                            cwd=GUARD.parents[2], text=True)
    test_bin, = [item["executable"] for item in map(json.loads, build.splitlines())
                 if item.get("executable")]
    with tempfile.TemporaryDirectory() as tmp:
        pactl = Path(tmp, "pactl")
        # The first read fails, as it can while the audio server is busy.
        pactl.write_text("""#!/bin/sh
if mkdir "$HOME/pactl-failed" 2>/dev/null; then exit 1; fi
cat "$HOME/sources.json"
""")
        pactl.chmod(0o700)
        # The private manager checks restoration, not the upstream fix.
        stub_manager(tmp, "0.5.22", shutil.which("wireplumber"))
        # A relative remote can fall back to the system server if our server exits.
        env = dict(POLICY_TEST=test_bin, PLASMAPODS_POLICY_LAB=tmp, HOME=tmp,
                   XDG_RUNTIME_DIR=tmp, XDG_CONFIG_HOME=tmp, XDG_STATE_HOME=tmp,
                   PIPEWIRE_RUNTIME_DIR=tmp, PIPEWIRE_REMOTE=str(Path(tmp, "pipewire-0").absolute()),
                   LC_ALL="C", PIPEWIRE_DEBUG="0",
                   PATH=tmp + os.pathsep + os.environ["PATH"])
        if "--mic" in sys.argv:
            env["PLASMAPODS_MIC_LAB"] = tmp
        sp.run(["dbus-run-session", "--config-file=session.conf", "--", sys.executable, "-B", "-c",
                "from autoswitch import isolated; isolated()"], env=env,
               cwd=Path(__file__).parent, check=True, timeout=32)
