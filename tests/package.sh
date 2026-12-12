#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
tar -xzf "target/plasmapods-linux-$(uname -m).tar.gz" -C "$tmp"
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data"
"$tmp/plasmapods/scripts/install" --prebuilt
cmp target/release/plasmapods "$HOME/.local/bin/plasmapods"
cmp packaging/plasmapods.service "$XDG_CONFIG_HOME/systemd/user/plasmapods.service"
diff -r plasmoid "$XDG_DATA_HOME/plasma/plasmoids/io.github.Lucenx9.PlasmaPods"
diff -r src "$tmp/plasmapods/src"
dbus-run-session -- bash -euo pipefail -s <<'TEST'
name=io.github.Lucenx9.PlasmaPods
"$HOME/.local/bin/plasmapods" --demo A2096 &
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
TEST
