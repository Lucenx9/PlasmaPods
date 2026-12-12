#!/bin/bash
# Run only inside a fresh, short-lived container, with an empty home.
set -euo pipefail
export HOME=/tmp/home XDG_CONFIG_HOME=/tmp/home/config DBUS_SYSTEM_BUS_ADDRESS=unix:path=/no-bluetooth
mkdir -p "$HOME"
cd /opt/test
dbus-run-session -- bash -euo pipefail -s <<'TEST'
./plasmapods --demo A3048 A2096 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..100}; do
    if ./plasmapods-cli status > /tmp/initial 2>/dev/null; then break; fi
    kill -0 "$pid"
    sleep .05
done
grep -q '"model": "A3048"' /tmp/initial
./plasmapods-cli mode anc
./plasmapods-cli status | grep '"mode": 2'
./plasmapods-cli disconnect
./plasmapods-cli status | grep '"status": "offline"'
TEST
