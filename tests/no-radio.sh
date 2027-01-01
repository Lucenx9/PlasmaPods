#!/bin/bash
set -euo pipefail
unset PYTHONOPTIMIZE
cd "$(dirname "$0")/.."
exec dbus-run-session --config-file=tests/session.conf -- bash -euo pipefail -s <<'TEST'
name=io.github.Lucenx9.PlasmaPods
tmp=$(mktemp -d)
export XDG_CONFIG_HOME="$tmp" XDG_STATE_HOME="$tmp/state" DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent/plasmapods
mkdir -p "$tmp/plasmapods"
prefs="$tmp/plasmapods/preferences.json"
trap 'if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; fi; rm -rf -- "$tmp"' EXIT

daemon=$PWD/target/debug/plasmapods
start_service() {
    "$daemon" &
    pid=$!
    for _ in {1..60}; do
        if busctl --user status "$name" >/dev/null 2>&1; then return; fi
        sleep .05
    done
    exit 1
}
stop_service() {
    kill "$pid"
    wait "$pid" || test "$?" -eq 143
    pid=
}
check_snapshot() {
    busctl --user --json=short call "$name" /PlasmaPods "$name" Wait s '' |
        python3 -c 'import json,sys
s=json.loads(json.load(sys.stdin)["data"][0])
assert s["status"]=="radio" and not s["demo"] and s["device"]["levels"]==[None]*3
expected=json.loads(sys.argv[1])
actual={key:s[key] for key in expected}
assert actual==expected, (actual,expected)' "$1"
}

start_service
check_snapshot '{"pause":true,"resume":true,"pauseLast":false,"duckMode":1,"duck":60,"duckResume":false,"alerts":true,"osd":true,"setup":true}'
# Saving another choice before answering must keep the setup offer.
busctl --user call "$name" /PlasmaPods "$name" Set ss language 1
stop_service
start_service
check_snapshot '{"language":1,"duckMode":1,"duck":60,"alerts":true,"osd":true,"setup":true}'
busctl --user call "$name" /PlasmaPods "$name" Set ss setup 0
check_snapshot '{"setup":false}'
stop_service
start_service
check_snapshot '{"language":1,"setup":false}'
stop_service
rm "$prefs"

# A directory in place of the file forces a read error even as root.
mkdir "$prefs"
start_service
check_snapshot '{"pause":false,"resume":false,"duck":0,"alerts":false,"osd":false,"setup":false}'
stop_service
rmdir "$prefs"

# Only global [pause, popup] defaults used an array. A fifth boolean
# in a pair's settings must not grant proximity by its position.
for damaged in '{' '{"pause":true,"popup":false,"devices":{"buds":[false,false,false,false,true]}}'; do
    echo "$damaged" > "$prefs"
    start_service
    check_snapshot '{"pause":false,"resume":false,"duck":0,"alerts":false,"osd":false,"error":"Settings unavailable"}'
    # Repairing the file does not make the running daemon's fallback safe to save.
    for contents in "$damaged" '{"pause":true,"popup":true,"controls":{"one":{"level":35},"two":{"level":0}}}'; do
        echo "$contents" > "$prefs"
        if busctl --user call "$name" /PlasmaPods "$name" Set ss language 2; then
            echo "Saved startup fallback over unreadable or repaired preferences" >&2
            exit 1
        fi
        test "$(cat "$prefs")" = "$contents"
        check_snapshot '{"language":0}'
    done
    stop_service
done
start_service
check_snapshot '{"error":""}'
busctl --user call "$name" /PlasmaPods "$name" Set ss language 2
python3 - "$prefs" <<'PY'
import json, sys
with open(sys.argv[1]) as file:
    saved = json.load(file)
assert saved["language"] == 2 and saved["controls"] == {"one":{"level":35},"two":{"level":0}}
PY
stop_service

echo '{"pause":false,"popup":false,"resume":false}' > "$prefs"
start_service
# Existing files keep the volume unchanged and the alerts and mode changes off unless they say otherwise.
check_snapshot '{"pause":false,"resume":false,"popup":false,"duck":0,"alerts":false,"osd":false,"setup":false}'
stop_service

echo '[true,false]' > "$prefs"
start_service
check_snapshot '{"pause":true,"resume":false,"popup":false,"duck":0,"alerts":false,"osd":false,"language":0,"setup":false}'
history_dir="$XDG_STATE_HOME/plasmapods/history"
mkdir -p "$history_dir"
echo '[]' > "$history_dir/00:11:22:33:44:55.json"
echo '[]' > "$history_dir/keep.json"
target/debug/plasmapods-cli history erase-all
test ! -e "$history_dir/00:11:22:33:44:55.json"
test -e "$history_dir/keep.json"
echo stale > "$tmp/plasmapods/preferences.$pid.tmp"
if busctl --user call "$name" /PlasmaPods "$name" Set ss mute 1 2>/dev/null; then exit 1; fi
busctl --user call "$name" /PlasmaPods "$name" Set ss language 2
test "$(stat -c %a "$prefs")" = 600
test "$(cat "$tmp/plasmapods/preferences.$pid.tmp")" = stale
stop_service
start_service
check_snapshot '{"pause":true,"resume":false,"popup":false,"language":2}'
kill -TERM "$pid"
wait "$pid"
pid=
# Invalid XDG roots must not make settings depend on the working directory.
export HOME="$tmp/home"
mkdir -p "$HOME/.config/plasmapods"
cp "$prefs" "$HOME/.config/plasmapods/preferences.json"
mkdir "$tmp/work"
cd "$tmp/work"
for root in "" relative; do
    export XDG_CONFIG_HOME="$root"
    start_service
    check_snapshot '{"language":2}'
    busctl --user call "$name" /PlasmaPods "$name" Set ss indicator 1
    test ! -e "${root:+$root/}plasmapods/preferences.json"
    stop_service
done
# The widget can request the installed updater even when Bluetooth is unavailable.
mkdir -p "$HOME/.local/bin"
cp "$daemon" "$HOME/.local/bin/plasmapods"
daemon=$HOME/.local/bin/plasmapods
touch "$HOME/.local/bin/plasmapods-update"
cat > "$HOME/.local/bin/systemctl" <<'STUB'
#!/bin/bash
case "$*" in
    "--user show "*)
        printf 'LoadState=loaded\nActiveState=inactive\nStatusText=\n\nActiveState=inactive\n' ;;
    "--user start --no-block plasmapods-update.service") test ! -e "$HOME/check" && touch "$HOME/check" ;;
    *) exit 1 ;;
esac
STUB
chmod +x "$HOME/.local/bin/systemctl"
export PATH="$HOME/.local/bin:$PATH" XDG_RUNTIME_DIR="$tmp"
# An inactive oneshot can be collected once its timer is disabled.
echo '{"status":"current","last":"2026-07-14 08:40:00"}' > "$tmp/plasmapods-update.json"
start_service
# Package updates replace executables while the service still handles requests.
rm "$daemon" "$daemon-update"
reply=$(busctl --user --auto-start=no --timeout=20s call "$name" /PlasmaPods "$name" Wait s '')
[[ $reply == 's "{'* ]]
busctl --user --json=short call "$name" /PlasmaPods "$name.Updates" UpdateStatus |
    python3 -c 'import sys,json
info=json.loads(json.load(sys.stdin)["data"][0])
assert info["update"]["last"]=="2026-07-14 08:40:00"
assert info["method"]=="user" and info["update"]["status"]=="current" and not info["update"]["automatic"]'
test ! -e "$HOME/check"
busctl --user call "$name" /PlasmaPods "$name.Updates" CheckUpdates
test -e "$HOME/check"
# The stub rejects the next start. D-Bus clients need a translatable error.
if error=$(busctl --user call "$name" /PlasmaPods "$name.Updates" CheckUpdates 2>&1); then exit 1; fi
[[ $error == *"Could not check for updates." ]] || { echo "$error" >&2; exit 1; }
stop_service
echo 'Offline startup, preferences migration and language persistence verified'
TEST
