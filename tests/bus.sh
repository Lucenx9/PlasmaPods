#!/bin/bash
set -euo pipefail
unset PYTHONOPTIMIZE
cd "$(dirname "$0")/.."
exec dbus-run-session --config-file=tests/session.conf -- bash -euo pipefail -s <<'TEST'
name=io.github.Lucenx9.PlasmaPods
# A test must never start an installed service such as the user's KWallet.
test "$(busctl --user call org.freedesktop.DBus / org.freedesktop.DBus ListActivatableNames)" = 'as 1 "org.freedesktop.DBus"'
cli=target/debug/plasmapods-cli
# Invalid arguments must show usage even when the service is stopped.
usage=$("$cli" --help)
test -n "$usage"
expect_usage() {
    local error
    if error=$("$cli" "$@" 2>&1); then exit 1; fi
    [[ $error == *"$usage"* ]] || { echo "$error" >&2; exit 1; }
}
expect_usage mode unknown
expect_usage rule music bad/id
expect_usage volume +5
call() { busctl --user --json=short call "$name" /PlasmaPods "$name" "$@" | python3 -c 'import json,sys; print(json.load(sys.stdin)["data"][0])'; }
target/debug/plasmapods --demo &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..50}; do busctl --user status "$name" >/dev/null 2>&1 && break; sleep .05; done
busctl --user --json=short call "$name" /PlasmaPods "$name.Updates" UpdateStatus |
    python3 -c 'import sys,json; s=json.loads(json.load(sys.stdin)["data"][0]); assert s["method"]=="demo" and s["version"]'
if busctl --user call "$name" /PlasmaPods "$name.Updates" CheckUpdates 2>/dev/null; then exit 1; fi
before=$(call Wait s '')
python3 - "$before" <<'REPORT'
import contextlib, io, json, runpy, sys
from unittest.mock import patch

state = json.loads(sys.argv[1])
assert state["hdMic"] == "ready" and state["rememberedHD"] == "plain"
assert state["hdMicKeepOn"] and state["hdMicDefault"] and not state["hdMicDictation"]
assert "hdMicMuted" not in state, "An idle input is not a call"
state["hdMicStats"] = {"aacDrops": 3, "opusErrors": 0, "serial": "private",
                       "stalls": "private", "aacUnits": -1, "firstPcmMs": True, "opusFrames": 0.25}
reply = json.dumps({"data": [json.dumps(state)]})
output = io.StringIO()
with patch("subprocess.check_output", return_value=reply), contextlib.redirect_stdout(output):
    runpy.run_path("scripts/diagnostics")
assert json.loads(output.getvalue())["hd_mic"] == {"aacDrops": 3, "opusErrors": 0}
REPORT
echo "$before" | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert s["pause"] and s["resume"] and not s["pauseLast"] and not s["duckResume"], (s["pause"], s["resume"], s["pauseLast"], s["duckResume"])'
test "$(call SerialNumbers | python3 -c 'import sys,json;print(json.load(sys.stdin)[0])')" = DEMO123
[[ $before != *DEMO123* ]]
revision=$(call Set ss rename "Caffè")
call Wait s "" | python3 -c 'import sys,json;s=json.load(sys.stdin); assert s["name"]=="Caffè" and s["revision"]==int(sys.argv[1])' "$revision"
if busctl --user call "$name" /PlasmaPods "$name" Set ss rename "   " 2>/dev/null; then exit 1; fi
echo "$before" | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["demo"] and s["device"]["levels"]==[86,92,64]'
call Set ss microphone 2
call SetFor sss demo-0 hdMic 0
call SetFor sss demo-0 hdMicDefault 0
revision=$(call SetFor sss demo-0 hdMicDictation 1)
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["hdMicDictation"] and not s["hdMicDefault"] and s["hdMic"]=="off" and s["revision"]==int(sys.argv[1])' "$revision"
call SetFor sss demo-0 hdMicDictation 0
call Wait s '' | python3 -c 'import json,sys; assert not json.load(sys.stdin)["hdMicDictation"]'
revision=$(call SetFor sss demo-0 hdMicDefault 1)
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["hdMicDefault"] and s["hdMic"]=="off" and s["revision"]==int(sys.argv[1])' "$revision"
call SetFor sss demo-0 hdMicDefault 0
call Wait s '' | python3 -c 'import json,sys; assert not json.load(sys.stdin)["hdMicDefault"]'
revision=$(call SetFor sss demo-0 hdMicKeepOn 1)
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["hdMicKeepOn"] and s["hdMic"]=="off" and s["revision"]==int(sys.argv[1])' "$revision"
call SetFor sss demo-0 hdMicKeepOn 0
call Wait s '' | python3 -c 'import json,sys; assert not json.load(sys.stdin)["hdMicKeepOn"]'
revision=$(call SetFor sss demo-0 hdMic 1)
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["hdMic"]=="active" and s["device"]["settings"]["microphone"]==2 and s["revision"]==int(sys.argv[1])' "$revision"
if busctl --user call "$name" /PlasmaPods "$name" Set ss hdMic 2 2>/dev/null; then exit 1; fi
call Set ss hdMic 0
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["hdMic"]=="off" and s["device"]["settings"]["microphone"]==2'
call Set ss mode 3
call Wait s "$before" | python3 -c 'import sys,json; assert json.load(sys.stdin)["device"]["settings"]["mode"]==3'
if timeout 2 target/debug/plasmapods --demo >/dev/null 2>&1; then exit 1; else test "$?" -ne 124; fi
if busctl --user call "$name" /PlasmaPods "$name" Set ss mode 99 2>/dev/null; then exit 1; fi
revision=$(call Set ss volume 23)
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["volume"]==23 and s["revision"]==int(sys.argv[1])' "$revision"
revision=$(call SetFor sss demo-0 mute 1)
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["muted"] and s["revision"]==int(sys.argv[1])' "$revision"
call Set ss resume 0
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["pause"] and not s["resume"]'
call Set ss resume 1
call Set ss duck 25
call Set ss stem 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["resume"] and s["duck"]==25 and s["device"]["stem"]'
call Set ss pause 0
if busctl --user call "$name" /PlasmaPods "$name" Set ss resume 1 2>/dev/null; then exit 1; fi
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["volume"]==23 and not s["pause"]'
call Set ss language 2
if busctl --user call "$name" /PlasmaPods "$name" Set ss language 3 2>/dev/null; then exit 1; fi
call Set ss disconnect 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["device"]["levels"]==[None]*3 and s["status"]=="offline"'
if busctl --user call "$name" /PlasmaPods "$name" Set ss volume 45 2>/dev/null; then exit 1; fi
call Set ss connect 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["status"]=="ready" and not s["pause"] and not s["resume"] and not s["device"]["stem"] and s["duck"]==25 and s["language"]==2'
call Wait s '' | python3 -c 'import json,sys,time; s=json.load(sys.stdin); assert 0 <= time.time()*1000 - s["connectedAt"] < 5000'
call SetFor sss demo-0 connectionShown 1
if busctl --user call "$name" /PlasmaPods "$name" SetFor sss demo-0 connectionShown now 2>/dev/null; then exit 1; fi
for model in A3053 A2096 A3454; do
    kill "$pid"
    wait "$pid" || test "$?" -eq 143
    target/debug/plasmapods --demo "$model" &
    pid=$!
    for _ in {1..50}; do busctl --user status "$name" >/dev/null 2>&1 && break; kill -0 "$pid"; sleep .05; done
    call Wait s '' | python3 -c 'import json,sys
s=json.load(sys.stdin)
d=s["device"]
assert d["model"]["number"]==sys.argv[1]
assert d["headphones"] == (sys.argv[1]!="A3053")
assert len(s["modes"])=={"A3053":0,"A2096":3,"A3454":4}[sys.argv[1]]' "$model"
    scripts/diagnostics | python3 -c 'import json,sys
report=json.load(sys.stdin)
assert report["model"]==sys.argv[1] and report["demo"]
assert report["battery_readings"]==[True]*(1 if report["headphones"] else 3)
assert "name" not in report and "device" not in report' "$model"
    if busctl --user call "$name" /PlasmaPods "$name" Set ss stem 1 2>/dev/null; then exit 1; fi
    if [[ $model != A3454 ]]; then
        if busctl --user call "$name" /PlasmaPods "$name" Set ss conversation 1 2>/dev/null; then exit 1; fi
    fi
    # Older clients never activate a trial. A new client can try it explicitly.
    if [[ $model == A2096 ]]; then
        if busctl --user call "$name" /PlasmaPods "$name" Set ss hdMic 1 2>/dev/null; then exit 1; fi
        call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["rememberedHD"] is None and s["hdMic"] is None and not s["hdMicTrial"]["aac"]'
        revision=$(call SetFor sss demo-0 tryHD 2)
        call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["revision"]==int(sys.argv[1]) and s["hdMic"]=="active" and s["hdMicTrial"]=={"dictation":True,"aac":False,"opus":False}' "$revision"
    else
        if busctl --user call "$name" /PlasmaPods "$name" Set ss tryHD 1 2>/dev/null; then exit 1; fi
        call Set ss hdMic 1
    fi
    call Set ss disconnect 1
    call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["device"]["model"] is None and s["hdMic"] is None'
    call Set ss connect 1
    if [[ $model == A2096 ]]; then
        call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["hdMic"] is None and not s["hdMicTrial"]["dictation"]'
    fi
    call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["device"]["model"]["number"]==sys.argv[1]' "$model"
done
kill "$pid"
wait "$pid" || test "$?" -eq 143
target/debug/plasmapods --demo A3048 A2096 &
pid=$!
for _ in {1..50}; do busctl --user status "$name" >/dev/null 2>&1 && break; kill -0 "$pid"; sleep .05; done
call Set ss indicator 1
call Set ss language 2
call Set ss pause 0
call Set ss popup 0
call Set ss pauseLast 1
call Set ss duckMode 2
call Set ss duckResume 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["pauseLast"] and s["duckMode"] == 2 and s["duckResume"]'
call Set ss duckMode 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert not s["duckResume"]'
call Set ss duck 40
if busctl --user call "$name" /PlasmaPods "$name" Set ss autoConnect 1 2>/dev/null; then exit 1; fi
call Set ss proximity 1
call Set ss autoConnect 1
call Set ss exportBattery 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["proximity"] and s["autoConnect"] and s["exportBattery"]'
call Set ss alerts 1
call Set ss osd 1
call Set ss output 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["alerts"] and s["osd"] and s["default_output"]'
first=$(call Wait s '' | python3 -c 'import json,sys; print(json.load(sys.stdin)["current"])')
second=$(call Wait s '' | python3 -c 'import json,sys; print(json.load(sys.stdin)["pairs"][1]["id"])')
call Set ss mode 3
call Set ss nextMode 1
call Set ss toggleConversation 1
# A held key runs its shortcut again.
if busctl --user call "$name" /PlasmaPods "$name" Set ss toggleConversation 1 2>/dev/null; then exit 1; fi
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin)["device"]["settings"]; assert s["mode"] == 2 and s["conversation"] == 0, s'
call Set ss mode 3
"$cli" status | python3 -c 'import json,sys;s=json.load(sys.stdin);assert s["mode"]==3 and s["model"]=="A3048"'
"$cli" diagnostics | python3 -c 'import json,sys;s=json.load(sys.stdin);assert s["wear_sensor_seen"] and "DEMO123" not in str(s) and "pairs" not in s'
"$cli" profile save music
"$cli" mode anc
"$cli" profile apply music
"$cli" rule music org.example.Player
for blank in "" "   "; do
    if "$cli" rule music "$blank" 2>/dev/null; then
        echo "Blank application ID accepted" >&2
        exit 1
    fi
done
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["profiles"][0]["app"] == "org.example.Player"'
# Removing the last rule stops observation. The playing app can change in that gap.
call Set ss demoApp org.example.Player
"$cli" rule music -
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["profiles"][0]["app"] is None'
call Set ss profileSave 1
call Set ss mode 2
call Set ss profileApply 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["device"]["settings"]["mode"]==3 and s["profiles"][0]["settings"]["mode"]==3'
call Set ss profileRule "1:org.example.Music"
# A manual choice can arrive before the first observation of the playing app.
call SetFor sss "$first" remember.mode 2
call Set ss demoApp ""
call Set ss demoApp ""
call Set ss demoApp org.example.Music
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["device"]["settings"]["mode"] == 2, "first poll undid manual mode"'
call Set ss demoApp org.example.Other
call Set ss demoApp org.example.Music
call Wait s '' | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert s["device"]["settings"]["mode"]==3 and s["savedControls"]["mode"]==2'
call Set ss mode 2
call Set ss demoApp ""
call Set ss demoApp org.example.Music
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["device"]["settings"]["mode"]==2'
# An unchanged rule must preserve the manual mode, even after saving another profile.
call Set ss profileSave 2
call Set ss profileRule "1:org.example.Music"
call Set ss demoApp org.example.Music
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["device"]["settings"]["mode"] == 2'
# Relink Music before the first app poll after reconnecting, then switch back while it plays.
call Set ss disconnect 1
call Set ss connect 1
call Set ss mode 3
call Set ss profileRule "1:"
call Set ss profileDetect 2
call Set ss demoApp org.example.Music
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["device"]["settings"]["mode"] == 2, "detected assignment ignored"'
call Set ss profileDelete 2
call Set ss profileRule "1:org.example.Music"
call Set ss demoApp org.example.Music
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["device"]["settings"]["mode"] == 3, "explicit assignment ignored"'
call Set ss profileDelete 1
if busctl --user call "$name" /PlasmaPods "$name" Set ss profileApply 1 2>/dev/null; then exit 1; fi
call Set ss mode 3
call Set ss level 12
call Set ss restore 1
call Set ss mode 2
call Set ss volume 41
call SetFor sss "$first" select "$first"
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["volume"] == 41'
call Set ss select "$second"
if busctl --user call "$name" /PlasmaPods "$name" SetFor sss "$first" pause 0 2>/dev/null; then exit 1; fi
# Older widgets can still name the previous pair for app preferences.
call SetFor sss "$first" language 1
revision=$(call SetFor sss "$first" indicator 0)
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["language"]==1 and not s["indicator"] and s["revision"]==int(sys.argv[1])' "$revision"
call SetFor sss "$first" language 2
call SetFor sss "$first" indicator 1
call SetFor sss "$first" setup 1
call Wait s '' | python3 -c 'import json,sys; assert json.load(sys.stdin)["setup"]'
call SetFor sss "$first" setup 0
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert not s["restore"] and not s["proximity"] and not s["autoConnect"] and not s["exportBattery"] and not s["alerts"] and not s["osd"] and not s["default_output"] and s["indicator"] and s["language"]==2 and s["pause"] and s["popup"] and not s["duck"] and s["device"]["headphones"]'
call Set ss select "$first"
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["restore"] and s["device"]["settings"]["mode"]==3 and s["device"]["settings"]["level"]==12 and not s["pause"] and not s["popup"] and s["duck"]==40 and not s["device"]["headphones"]'
call Set ss forget "$first"
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert not s["proximity"] and not s["autoConnect"]'
call Set ss proximity 1
call Set ss proximity 0
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert not s["proximity"] and not s["autoConnect"]'
call Set ss restore 0
call Set ss history 1
"$cli" history clear
call Set ss history 1
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["history_enabled"] and not s["history"]["samples"], "repeated consent recorded a cached reading"'
"$cli" disconnect
"$cli" history clear
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert s["history_enabled"] and not s["history"]["samples"]'
"$cli" history off
call Wait s '' | python3 -c 'import json,sys; assert not json.load(sys.stdin)["history_enabled"]'
"$cli" connect
call Set ss history 1
"$cli" history erase-all
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert not s["history_enabled"] and not s["history"]["samples"]'
call Wait s '' | python3 -c 'import json,sys; s=json.load(sys.stdin); assert not s["restore"] and s["device"]["settings"]["level"]==42'
# Forget only the confirmed pair. A stale target must never erase the new selection.
call Set ss select demo-1
call Set ss history 1
call Set ss popup 0
call Set ss select demo-0
call Set ss proximity 1
call Set ss autoConnect 1
call Set ss history 1
call Set ss profileSave 1
call Set ss profileRule "1:org.example.Player"
call Set ss remember.level 35
call Set ss remember.stem 1
if busctl --user call "$name" /PlasmaPods "$name" SetFor sss demo-1 forgetPair demo-1 2>/dev/null; then exit 1; fi
if busctl --user call "$name" /PlasmaPods "$name" SetFor sss demo-0 forgetPair demo-1 2>/dev/null; then exit 1; fi
call Wait s '' | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert s["history"]["samples"] and s["savedControls"]["level"]==35 and s["autoConnect"]
assert s["device"]["stem"] and s["savedControls"]["stem"]==1'
call SetFor sss demo-0 forgetPair demo-0
call Wait s '' | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert s["current"]=="demo-0" and s["status"]=="ready" and len(s["pairs"])==2
assert not any(s[k] for k in ["savedControls","proximity","autoConnect","history_enabled","restore","exportBattery"])
assert not s["history"]["samples"] and not s["nearby"]
assert not s["device"]["stem"], "Forgotten pair can still skip tracks"
assert all(not p["settings"] and not p["app"] for p in s["profiles"])
assert s["language"]==2 and s["indicator"]'
call Set ss select demo-1
call Wait s '' | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert not s["popup"] and s["history_enabled"] and s["history"]["samples"]'
call Set ss select demo-0
call Wait s '' | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert not s["savedControls"] and not s["history_enabled"] and not s["proximity"]'
# Forgetting another pair must keep the latest HD choices, even after an opt-out.
call SetFor sss demo-0 hdMic 0
for key in hdMicKeepOn hdMicDefault hdMicDictation; do
    call SetFor sss demo-0 "$key" 0
    call SetFor sss demo-0 "$key" 1
done
call Set ss select demo-1
call SetFor sss demo-1 forgetPair demo-1
call Set ss select demo-0
call Wait s '' | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert s["hdMicKeepOn"] and s["hdMicDefault"] and s["hdMicDictation"], "Forgetting demo-1 reset HD choices on demo-0"'
TEST
