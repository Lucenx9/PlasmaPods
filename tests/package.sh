#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
tar -xzf "target/plasmapods-linux-$(uname -m).tar.gz" -C "$tmp"
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data"
"$tmp/plasmapods/scripts/install" --prebuilt
cmp target/release/plasmapods "$HOME/.local/bin/plasmapods"
cmp target/release/plasmapods-cli "$HOME/.local/bin/plasmapods-cli"
cmp packaging/plasmapods.service "$XDG_CONFIG_HOME/systemd/user/plasmapods.service"
diff -r plasmoid "$XDG_DATA_HOME/plasma/plasmoids/io.github.Lucenx9.PlasmaPods"
diff -r src "$tmp/plasmapods/src"
# Exercise actual desktop action discovery with a temporary home, display and private buses.
accel=$(command -v kglobalacceld || true)
for candidate in /usr/lib{,/*}/libexec/kglobalacceld; do
    if [[ -x "$candidate" ]]; then accel=$candidate; break; fi
done
if [[ -n "$accel" ]] && command -v xvfb-run >/dev/null && command -v xauth >/dev/null; then
    export XDG_RUNTIME_DIR="$tmp/run" XDG_CACHE_HOME="$tmp/cache"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    XDG_DATA_DIRS="$XDG_DATA_HOME" QT_NO_XDG_DESKTOP_PORTAL=1 QT_QPA_PLATFORM=xcb XDG_SESSION_TYPE=x11 \
        dbus-run-session -- xvfb-run -a bash -euo pipefail -s "$accel" <<'SHORTCUTS'
unset WAYLAND_DISPLAY
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
"$1" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..100}; do
    if busctl --user status org.kde.kglobalaccel >/dev/null 2>&1; then break; fi
    kill -0 "$pid"
    sleep .05
done
busctl --user --json=short call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel \
    allActionsForComponent as 1 io.github.Lucenx9.PlasmaPods.desktop |
    python3 -c 'import json, sys
actions = json.load(sys.stdin)["data"][0]
assert {row[1] for row in actions} == {"Off", "NoiseCancellation", "Transparency", "Adaptive"}, actions
print("KGlobalAccel registered all four listening shortcuts")'
SHORTCUTS
else
    echo "Skipping KGlobalAccel registration check (requires kglobalacceld, xvfb-run and xauth)"
fi
dbus-run-session -- bash -euo pipefail -s <<'TEST'
name=io.github.Lucenx9.PlasmaPods
"$HOME/.local/bin/plasmapods" --demo A2096 A3048 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..60}; do
    if busctl --user status "$name" >/dev/null 2>&1; then break; fi
    kill -0 "$pid"
    sleep .05
done
busctl --user --json=short call "$name" /PlasmaPods "$name" Wait s '' |
    python3 -c 'import json,sys
s=json.loads(json.load(sys.stdin)["data"][0])
assert s["demo"] and s["device"]["headphones"] and s["device"]["model"]["number"]=="A2096"'
python3 - <<'PY'
import configparser, json, os, shlex, subprocess

service = "io.github.Lucenx9.PlasmaPods"
bus = ["busctl", "--user", "--json=short", "call", service, "/PlasmaPods", service]

def snapshot():
    return json.loads(json.loads(subprocess.check_output(bus + ["Wait", "s", ""]))["data"][0])

shortcuts = configparser.ConfigParser(interpolation=None)
with open(os.path.join(os.environ["XDG_DATA_HOME"], "kglobalaccel", service + ".desktop")) as f:
    shortcuts.read_file(f)

def activate(action):
    assert action in shortcuts["Desktop Entry"]["Actions"].split(";")
    command = shortcuts["Desktop Action " + action]["Exec"]
    subprocess.run(shlex.split(command), check=True, stdout=subprocess.DEVNULL)
    return snapshot()["device"]["settings"]["mode"]

assert activate("Off") == 1
assert activate("NoiseCancellation") == 2
assert activate("Transparency") == 3
pro = snapshot()["pairs"][1]["id"]
subprocess.run(bus + ["Set", "ss", "select", pro], check=True, stdout=subprocess.DEVNULL)
assert activate("Transparency") == 3
assert activate("Adaptive") == 4
cli = os.path.expanduser("~/.local/bin/plasmapods-cli")
subprocess.run([cli, "mode", "anc"], check=True)
assert json.loads(subprocess.check_output([cli, "status"]))["mode"] == 2

# Simulate two fixed KDE Connect Run Commands and the phone user's Bluetooth actions.
def remote(action):
    subprocess.run(["/bin/sh", "-c", '"$HOME/.local/bin/plasmapods-cli" ' + action], check=True)

remote("disconnect")
assert snapshot()["status"] == "offline"
assert not any(pair["connected"] for pair in snapshot()["pairs"])
remote("connect")
assert snapshot()["status"] == "ready" and snapshot()["current"] == pro
PY
TEST
