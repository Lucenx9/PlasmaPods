"""Catch a busy loop or excessive resident memory in the Linux debug demo."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

# Generous smoke limits, measured without a widget or any real Bluetooth sessions.
MAX_CORE_PERCENT = 25
MAX_PEAK_MIB = 128
BIN = Path(__file__).resolve().parents[1] / "target/debug"


def cpu_seconds(proc):
    # /proc/PID/stat fields 14 and 15, after the parenthesized process name.
    fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def ready():
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        reply = subprocess.run([BIN / "plasmapods-cli", "status"], capture_output=True, timeout=2)
        if reply.returncode == 0:
            state = json.loads(reply.stdout)
            if (state["demo"], state["status"], state["model"]) == (True, "ready", "A3048"):
                return
        time.sleep(0.05)
    raise RuntimeError("Demo service did not become ready")


def check():
    os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = os.environ["DBUS_SESSION_BUS_ADDRESS"]
    with subprocess.Popen([BIN / "plasmapods", "--demo", "A3048"]) as daemon:
        try:
            proc = Path("/proc", str(daemon.pid))
            ready()
            start = time.monotonic()
            cpu = cpu_seconds(proc)
            time.sleep(2)
            percent = 100 * (cpu_seconds(proc) - cpu) / (time.monotonic() - start)
            ready()
            status = (proc / "status").read_text().splitlines()
            peak = next(int(line.split()[1]) for line in status if line.startswith("VmHWM:")) / 1024
            print(f"Demo idle CPU {percent:.1f}% of one core, peak RSS {peak:.1f} MiB")
            if percent > MAX_CORE_PERCENT or peak > MAX_PEAK_MIB:
                raise RuntimeError(f"Demo exceeds {MAX_CORE_PERCENT}% CPU or {MAX_PEAK_MIB} MiB")
        finally:
            daemon.terminate()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=tmp, XDG_DATA_HOME=tmp,
                   XDG_DATA_DIRS=tmp, XDG_RUNTIME_DIR=tmp)
        subprocess.run(["dbus-run-session", "--config-file=session.conf", "--", sys.executable, "-B", "-c",
                        "from resources import check; check()"],
                       cwd=Path(__file__).resolve().parent, env=env, check=True)
