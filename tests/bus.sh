#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
exec dbus-run-session -- bash -euo pipefail -s <<'TEST'
name=io.github.Lucenx9.PlasmaPods
call() { busctl --user --json=short call "$name" /PlasmaPods "$name" "$@" | python3 -c 'import json,sys; print(json.load(sys.stdin)["data"][0])'; }
target/debug/plasmapods --demo &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..50}; do busctl --user status "$name" >/dev/null 2>&1 && break; sleep .05; done
before=$(call Wait s '')
echo "$before" | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["demo"] and s["device"]["levels"]==[86,92,64]'
call Set ss mode 3
call Wait s "$before" | python3 -c 'import sys,json; assert json.load(sys.stdin)["device"]["settings"]["mode"]==3'
if timeout 2 target/debug/plasmapods --demo >/dev/null 2>&1; then exit 1; else test "$?" -ne 124; fi
if busctl --user call "$name" /PlasmaPods "$name" Set ss mode 99 2>/dev/null; then exit 1; fi
call Set ss volume 23
call Set ss pause 0
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["volume"]==23 and not s["pause"]'
call Set ss language 2
if busctl --user call "$name" /PlasmaPods "$name" Set ss language 3 2>/dev/null; then exit 1; fi
call Set ss disconnect 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["device"]["levels"]==[None]*3 and s["status"]=="offline"'
if busctl --user call "$name" /PlasmaPods "$name" Set ss volume 45 2>/dev/null; then exit 1; fi
call Set ss connect 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["status"]=="ready" and not s["pause"] and s["language"]==2'
TEST
