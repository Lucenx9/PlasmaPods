#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
exec dbus-run-session -- bash -euo pipefail -s <<'TEST'
name=io.github.Lucenx9.PlasmaPods
tmp=$(mktemp -d)
export XDG_CONFIG_HOME="$tmp" XDG_STATE_HOME="$tmp/state" DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent/plasmapods
mkdir -p "$tmp/plasmapods"
echo '[true,false]' > "$tmp/plasmapods/preferences.json"
trap 'if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; fi; rm -rf -- "$tmp"' EXIT

start_service() {
    target/debug/plasmapods &
    pid=$!
    for _ in {1..60}; do
        if busctl --user status "$name" >/dev/null 2>&1; then return; fi
        sleep .05
    done
    exit 1
}
check_snapshot() {
    busctl --user --json=short call "$name" /PlasmaPods "$name" Wait s '' |
        python3 -c 'import json,sys
s=json.loads(json.load(sys.stdin)["data"][0])
assert s["status"]=="radio" and not s["demo"] and s["device"]["levels"]==[None]*3
assert s["pause"] and not s["popup"] and s["language"]==int(sys.argv[1])' "$1"
}

start_service
check_snapshot 0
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
test "$(stat -c %a "$tmp/plasmapods/preferences.json")" = 600
test "$(cat "$tmp/plasmapods/preferences.$pid.tmp")" = stale
kill "$pid"
wait "$pid" || test "$?" -eq 143
pid=
PLASMAPODS_EXPERIMENTAL_MIC=1 start_service
check_snapshot 2
kill -TERM "$pid"
wait "$pid"
pid=
echo 'Offline startup, preferences migration and language persistence verified'
TEST
