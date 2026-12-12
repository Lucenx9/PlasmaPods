#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
exec dbus-run-session -- bash -euo pipefail -s <<'TEST'
name=io.github.Lucenx9.PlasmaPods
XDG_CONFIG_HOME=/nonexistent/plasmapods DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent/plasmapods target/debug/plasmapods &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..60}; do busctl --user status "$name" >/dev/null 2>&1 && break; sleep .05; done
busctl --user --json=short call "$name" /PlasmaPods "$name" Wait s '' |
    python3 -c 'import json,sys; s=json.loads(json.load(sys.stdin)["data"][0]); assert s["status"]=="radio" and not s["demo"] and s["device"]["levels"]==[None]*3'
kill -0 "$pid"
echo 'Avvio senza radio verificato'
if busctl --user call "$name" /PlasmaPods "$name" Set ss mute 1 2>/dev/null; then exit 1; fi
TEST
