#!/bin/bash
set -euo pipefail
unset PYTHONOPTIMIZE
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export archive
archive="plasmapods-linux-$(uname -m).tar.gz"
export prefix=
if [[ $(uname -m) == aarch64 ]]; then prefix=aarch64/; fi
tar -xzf "target/$archive" -C "$tmp"
test ! -e "$tmp/plasmapods/.scratch"
for file in Cargo.toml Cargo.lock LICENSE NOTICE; do
    cmp "$file" "$tmp/plasmapods/$file"
done
export XDG_RUNTIME_DIR="$tmp/runtime"
mkdir -m700 "$XDG_RUNTIME_DIR"
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" XDG_STATE_HOME="$tmp/state"
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$tmp/no-system" DBUS_SESSION_BUS_ADDRESS="unix:path=$tmp/no-session"
scripts="$tmp/plasmapods/scripts"
# Never talk to the desktop user manager or GitHub, even on a developer machine.
export SYSTEMCTL_LOG="$tmp/systemctl.log" GH_LOG="$tmp/gh.log" CURL_LOG="$tmp/curl.log" FIXTURE="$tmp"
mkdir "$tmp/mock"
export GNUPGHOME=$tmp/issuer
mkdir -m700 "$GNUPGHOME"
gpg --batch --pinentry-mode loopback --passphrase '' --quick-generate-key 'Test only' rsa2048 sign 1d
sign_feed() {
    gpg --batch --yes --detach-sign -o "$tmp/releases.sig" "$tmp/releases"
}
# The production pin must match the shipped key. Use a disposable key for signed fixtures.
key=$tmp/plasmapods/target/repository.gpg
pin=$(sha256sum "$key" | cut -d' ' -f1)
grep -Fx "        key_digest=$pin" scripts/get
gpg --export > "$key"
sed "s/$pin/$(sha256sum "$key" | cut -d' ' -f1)/" scripts/get > "$tmp/get"
cat > "$tmp/mock/busctl" <<'STUB'
#!/bin/bash
if [[ $* == *"--auto-start=no"* ]]; then
    [[ ! -e "$FIXTURE/fail-health" ]] || exit 1
    echo 's "{}"'
else
    exec /usr/bin/busctl "$@"
fi
STUB
cat > "$tmp/mock/notify-send" <<'STUB'
#!/bin/bash
echo "$*" >> "$FIXTURE/notifications"
exit 1
STUB
cat > "$tmp/mock/systemctl" <<'STUB'
#!/bin/bash
echo "$*" >> "$SYSTEMCTL_LOG"
case "$*" in
    "--user is-active --quiet plasmapods.service")
        if [[ -e "$FIXTURE/stopped" ]]; then exit 3; fi ;;
    "--user enable --now plasmapods.service")
        if [[ -e "$FIXTURE/fail-enable" ]]; then exit 1; fi ;;
    "--user enable --now plasmapods-update.timer")
        if [[ -e "$FIXTURE/fail-timer" ]]; then exit 1; fi ;;
    "--user stop plasmapods-update.service")
        if [[ -e "$FIXTURE/fail-stop" ]]; then exit 1; fi
        if [[ ! -f "$XDG_CONFIG_HOME/systemd/user/plasmapods-update.service" ]]; then exit 5; fi ;;
    "--user show --property=ActiveState --value plasmapods-update.service")
        if [[ -e "$FIXTURE/still-active" ]]; then echo active; else echo inactive; fi ;;
    "--user show --property=LoadState --value plasmapods-update.service")
        if [[ -f "$XDG_CONFIG_HOME/systemd/user/plasmapods-update.service" ]]; then
            echo loaded
        else
            echo not-found
        fi ;;
esac
if [[ $* == "--user try-restart plasmapods.service" && -e "$FIXTURE/fail-restart" ]]; then
    rm "$FIXTURE/fail-restart"
    exit 1
fi
STUB
cat > "$tmp/mock/gh" <<'STUB'
#!/bin/bash
set -eu
echo "$*" >> "$GH_LOG"
exit 1
STUB
cat > "$tmp/mock/curl" <<'STUB'
#!/bin/bash
set -eu
url=${!#}
echo "$url" >> "$CURL_LOG"
while (( $# )); do
    if [[ $1 == --output ]]; then exec > "$2"; break; fi
    shift
done
case "$url" in
    https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/packaging/"${prefix}releases.sha256")
        cat "$FIXTURE/releases" ;;
    https://plasmapods.github.io/packages/"${prefix}releases.sha256.sig")
        cat "$FIXTURE/releases.sig" ;;
    https://github.com/Lucenx9/PlasmaPods/releases/download/*/"$archive")
        cat "$FIXTURE/new.tar.gz"
        if [[ -e "$FIXTURE/untrusted" ]]; then echo tampered; fi ;;
    *) exit 1 ;;
esac
STUB
cat > "$tmp/mock/mv" <<'STUB'
#!/bin/bash
if [[ -e "$FIXTURE/kill-install" && ${!#} == */plasmapods-update ]]; then
    rm "$FIXTURE/kill-install"
    kill -KILL "$PPID"
    exit 1
fi
exec /usr/bin/mv "$@"
STUB
chmod +x "$tmp/mock/"*
export PATH="$tmp/mock:$PATH"
mkdir "$tmp/limited"
for tool in dirname install cp mkdir; do
    ln -s "$(command -v "$tool")" "$tmp/limited/$tool"
done
if PATH="$tmp/limited" "$scripts/install" --prebuilt >"$tmp/report" 2>&1; then
    echo "Install succeeded without busctl" >&2
    exit 1
fi
grep -q busctl "$tmp/report"
test ! -e "$HOME/.local"
"$scripts/doctor" --prebuilt
# A failed first activation rolls back the files and the user manager's view.
touch "$tmp/fail-enable"
if "$scripts/install" --prebuilt; then exit 1; fi
rm "$tmp/fail-enable"
test ! -e "$XDG_CONFIG_HOME/systemd/user/plasmapods.service"
tail -1 "$SYSTEMCTL_LOG" | grep -Fx -- '--user daemon-reload' || {
    echo "Missing reload after rollback" >&2
    exit 1
}
"$scripts/install" --prebuilt
test ! -e "$GH_LOG"
grep -qx -- '--user enable --now plasmapods-update.timer' "$SYSTEMCTL_LOG"
test -x "$HOME/.local/bin/plasmapods-update"
id=io.github.Lucenx9.PlasmaPods
widget="$XDG_DATA_HOME/plasma/plasmoids/$id"
mkdir -p "$XDG_CONFIG_HOME/plasmapods" "$XDG_STATE_HOME/plasmapods"
prefs="$XDG_CONFIG_HOME/plasmapods/preferences.json"
history="$XDG_STATE_HOME/plasmapods/history"
echo retained > "$prefs"
echo retained > "$history"
# An incomplete update must leave the working widget intact.
mv "$tmp/plasmapods/plasmoid/metadata.json" "$tmp/metadata.json"
if "$scripts/install" --prebuilt >"$tmp/report" 2>&1; then
    echo "Install succeeded with an incomplete widget" >&2
    exit 1
fi
cmp "$tmp/metadata.json" "$widget/metadata.json"
mv "$tmp/metadata.json" "$tmp/plasmapods/plasmoid/metadata.json"
echo stale > "$widget/obsolete.qml"
ln -s "$prefs" "$widget/dangling"
"$scripts/install" --prebuilt
grep -qx retained "$prefs"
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
        dbus-run-session --config-file=tests/session.conf -- xvfb-run -a bash -euo pipefail -s "$accel" <<'SHORTCUTS'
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
assert {row[1] for row in actions} == {
    "Off", "NoiseCancellation", "Transparency", "Adaptive",
    "NextMode", "ConversationAwareness", "Connect", "Disconnect"}, actions
print("KGlobalAccel registered every shortcut")'
SHORTCUTS
else
    echo "Skipping KGlobalAccel registration check (requires kglobalacceld, xvfb-run and xauth)"
fi
dbus-run-session --config-file=tests/session.conf -- bash -euo pipefail -s <<'TEST'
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
    return snapshot()["device"]["settings"].get("mode")

assert activate("Off") == 1
assert activate("NoiseCancellation") == 2
assert activate("Transparency") == 3
pro = snapshot()["pairs"][1]["id"]
subprocess.run(bus + ["Set", "ss", "select", pro], check=True, stdout=subprocess.DEVNULL)
assert activate("Transparency") == 3
assert activate("Adaptive") == 4
assert activate("NextMode") == 2
before = snapshot()["device"]["settings"]["conversation"]
activate("ConversationAwareness")
assert snapshot()["device"]["settings"]["conversation"] == 1 - before
activate("Disconnect")
assert snapshot()["status"] == "offline"
activate("Connect")
assert snapshot()["status"] == "ready" and snapshot()["current"] == pro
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

# Exercise the installed updater with a synthetic release feed and the real tarball.
updater="$HOME/.local/bin/plasmapods-update"
result="$XDG_RUNTIME_DIR/plasmapods-update.json"
check_result() {
    python3 -c 'import json,sys
info=json.load(open(sys.argv[1]))
assert info["status"]==sys.argv[2] and info["last"]' "$result" "$1"
}
python3 -I tests/update.py "$updater"
tar -C "$tmp" -czf "$tmp/new.tar.gz" plasmapods
tag=v$(./scripts/version check)
digest=$(sha256sum "$tmp/new.tar.gz" | cut -d' ' -f1)
echo "$digest  $tag/$archive" > "$tmp/releases"
sign_feed
"$updater"
test "$(wc -l < "$tmp/curl.log")" = 2
check_result current
test ! -e "$tmp/notifications"
echo "$digest  v99.0.0/$archive" > "$tmp/releases"
# Keep real signature checks but skip the waits between failed attempts.
if python3 -I - "$updater" >"$tmp/report" 2>&1 <<'PYTHON'
import runpy, sys, time
time.sleep = lambda seconds: None
runpy.run_path(sys.argv.pop(1), run_name="__main__")
PYTHON
then exit 1; fi
grep -q 'Could not verify the release signature' "$tmp/report"
test "$(wc -l < "$tmp/curl.log")" = 10
test ! -e "$result"
echo "$digest  $tag/$archive" > "$tmp/releases"
sed -i 's/"Version": "[^"]*"/"Version": "0.0.0-beta.1"/' "$widget/metadata.json"
echo previous > "$widget/old.qml"
echo previous >> "$HOME/.local/bin/plasmapods"
for fault in untrusted fail-restart fail-health; do
    touch "$tmp/$fault"
    if "$updater" >"$tmp/report" 2>&1; then
        echo "Unexpected update success during $fault" >&2
        exit 1
    fi
    grep -qx previous "$widget/old.qml"
    tail -c 9 "$HOME/.local/bin/plasmapods" | grep -qx previous
    if [[ $fault == untrusted ]]; then
        grep -q 'SHA-256' "$tmp/report"
        rm "$tmp/untrusted"
    else
        grep -q 'Restored the previous installation' "$tmp/report"
        rm -f "$tmp/$fault"
    fi
done
test ! -e "$tmp/notifications"
# The next update repeats one killed while it replaces the updater and removes what it left.
touch "$tmp/kill-install"
if "$updater"; then echo "Update survived a kill" >&2; exit 1; fi
test -n "$(find "$HOME" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" -name '.plasmapods*')"
mkdir "$HOME/.plasmapods-update.download"
touch -d '2 days ago' "$HOME/.plasmapods-update.download"
LANGUAGE=it "$updater"
check_result updated
leftovers=$(find "$HOME" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" -name '.plasmapods*')
test -z "$leftovers"
grep -F "PlasmaPods aggiornato alla versione ${tag#v}" "$tmp/notifications"
grep -F "releases/tag/$tag" "$tmp/notifications"
diff -r plasmoid "$widget"
cmp target/release/plasmapods "$HOME/.local/bin/plasmapods"
grep -qx retained "$prefs"
grep -qx retained "$history"
# A stable install must never return to betas. Reinstallation preserves timer opt-out.
sed -i 's/"Version": "[^"]*"/"Version": "0.1.0"/' "$widget/metadata.json"
echo "$digest  v99.0.0-beta.1/$archive" > "$tmp/releases"
sign_feed
"$updater"
echo "$digest  v0.0.1/$archive" > "$tmp/releases"
sign_feed
"$updater"
echo "$digest  ../invalid/$archive" > "$tmp/releases"
sign_feed
if "$updater" >"$tmp/report" 2>&1; then
    echo "Accepted malformed release list" >&2
    exit 1
fi
grep -q 'Invalid' "$tmp/report"
test ! -e "$GH_LOG"
# Beta 4 delegates the installation but never records the result itself.
test ! -e "$result"
cp "$widget/metadata.json" "$tmp/previous.json"
PLASMAPODS_UPDATE_FROM="$tmp/previous.json" "$scripts/install" --prebuilt
check_result updated
"$scripts/install" --prebuilt --no-auto-update
grep -qx -- '--user disable --now plasmapods-update.timer' "$SYSTEMCTL_LOG"
touch "$tmp/stopped"
SYSTEMCTL_LOG="$tmp/stopped.log" "$scripts/install" --prebuilt
rm "$tmp/stopped"
grep -Fx -- '--user is-active --quiet plasmapods.service' "$tmp/stopped.log"
if grep -Eq ' (enable|start|restart|try-restart) .*plasmapods\.service$' "$tmp/stopped.log"; then exit 1; fi
if grep -Fq 'plasmapods-update.timer' "$tmp/stopped.log"; then exit 1; fi
test "$(grep -c -- '--user enable --now plasmapods-update.timer' "$SYSTEMCTL_LOG")" = 1

reject_symlink() {
    local action args
    for action in install uninstall; do
        args=()
        if [[ $action == install ]]; then args=(--prebuilt); fi
        if XDG_DATA_HOME="$1" "$scripts/$action" "${args[@]}" >"$tmp/report" 2>&1; then
            echo "Unsafe $action through $2" >&2
            exit 1
        fi
        grep -q Unsafe "$tmp/report"
    done
}
ln -s "$tmp" "$tmp/alias"
reject_symlink "$tmp/alias/data" "an XDG ancestor"
test -f "$widget/metadata.json"

mv "$XDG_DATA_HOME/plasma" "$tmp/other"
ln -s "$tmp/other" "$XDG_DATA_HOME/plasma"
reject_symlink "$XDG_DATA_HOME" "a symlink inside the data directory"
test -x "$HOME/.local/bin/plasmapods"
test -f "$widget/metadata.json"
rm "$XDG_DATA_HOME/plasma"
mv "$tmp/other" "$XDG_DATA_HOME/plasma"
# Keep files on a real stop failure, but allow recovery from a missing updater.
touch "$tmp/fail-stop"
if "$scripts/uninstall"; then exit 1; fi
rm "$tmp/fail-stop"
test -x "$HOME/.local/bin/plasmapods"
rm "$XDG_CONFIG_HOME/systemd/user/plasmapods-update.service"
touch "$tmp/still-active"
if "$scripts/uninstall"; then exit 1; fi
rm "$tmp/still-active"
test -x "$HOME/.local/bin/plasmapods"
check_result updated
"$scripts/uninstall" || { echo "Missing update unit blocked removal" >&2; exit 1; }
test ! -e "$result"
"$scripts/uninstall"
"$scripts/install" --prebuilt --no-auto-update
test "$(grep -c -- '--user enable --now plasmapods-update.timer' "$SYSTEMCTL_LOG")" = 1
# A manual update can still be running when the timer file is missing.
rm "$XDG_CONFIG_HOME/systemd/user/plasmapods-update.timer"
touch "$tmp/fail-stop"
if "$scripts/uninstall"; then echo "Removed files despite a failed updater stop" >&2; exit 1; fi
test -x "$HOME/.local/bin/plasmapods-update"
rm "$tmp/fail-stop"
"$scripts/uninstall"
for file in "$XDG_DATA_HOME/plasmapods-update.gpg" "$HOME"/.local/bin/plasmapods{,-cli,-update} "$widget" "$XDG_CONFIG_HOME"/systemd/user/plasmapods-update.{timer,service} \
    "$XDG_DATA_HOME/kglobalaccel/$id.desktop" "$XDG_CONFIG_HOME/systemd/user/plasmapods.service"; do
    test ! -e "$file"
done
grep -qx retained "$prefs"
grep -qx retained "$history"

# The Store owns the applet even after the timer upgrades or removes the service.
mkdir -p "$widget.Store"
echo retained > "$widget.Store/metadata.json"
service="$XDG_DATA_HOME/plasmapods-service.json"
touch "$tmp/fail-timer"
: > "$SYSTEMCTL_LOG"
if "$scripts/install" --prebuilt --service-only; then exit 1; fi
test ! -e "$service"
test ! -e "$HOME/.local/bin/plasmapods"
test ! -e "$XDG_CONFIG_HOME/systemd/user/plasmapods.service"
grep -Fx -- '--user disable --now plasmapods-update.timer' "$SYSTEMCTL_LOG"
grep -Fx -- '--user disable --now plasmapods.service' "$SYSTEMCTL_LOG"
rm "$tmp/fail-timer"
"$scripts/install" --prebuilt --service-only
test ! -e "$widget"
sed -i 's/"Version": "[^"]*"/"Version": "0.0.0-beta.1"/' "$service"
echo "$digest  $tag/$archive" > "$tmp/releases"
sign_feed
rm -f "$tmp/notifications"
"$updater"
check_result updated
grep -F "releases/tag/$tag" "$tmp/notifications"
if grep -q widget "$tmp/notifications"; then exit 1; fi
cmp plasmoid/metadata.json "$service"
test ! -e "$widget"
if "$scripts/install" --prebuilt; then exit 1; fi
"$scripts/uninstall"
test ! -e "$service"
grep -qx retained "$widget.Store/metadata.json"

# Exercise the exact stdin entry point with the real archive and no network.
# The build container runs as root. Verify refusal, then use an unprivileged user.
runner=()
if (( EUID == 0 )); then
    if bash <"$tmp/get" >"$tmp/report" 2>&1; then exit 1; fi
    grep -q 'without sudo' "$tmp/report"
    runner=(setpriv --reuid=nobody --regid=nogroup --clear-groups)
    mkdir "$tmp/desktop"
    chown nobody "$tmp/desktop"
    export HOME="$tmp/desktop" XDG_CONFIG_HOME="$tmp/desktop/config" XDG_DATA_HOME="$tmp/desktop/data"
    export GH_LOG="$HOME/gh.log" CURL_LOG="$HOME/curl.log" SYSTEMCTL_LOG="$HOME/systemctl.log"
    widget="$XDG_DATA_HOME/plasma/plasmoids/$id"
    chmod 711 "$tmp"
    chmod 755 "$tmp/mock" "$tmp/mock/"*
    chmod 644 "$tmp/new.tar.gz"
fi
chmod 644 "$tmp/releases" "$tmp/releases.sig" "$tmp/get"
export GNUPGHOME=$HOME/.gnupg
touch "$tmp/untrusted"
if "${runner[@]}" bash <"$tmp/get" >"$tmp/report" 2>&1; then
    echo "Installed an unverified download" >&2
    exit 1
fi
if grep -Fq 'AirPods for KDE Plasma' "$tmp/report"; then exit 1; fi
test ! -e "$widget"
rm "$tmp/untrusted"
cp "$tmp/releases.sig" "$tmp/good.sig"
echo invalid > "$tmp/releases.sig"
if "${runner[@]}" bash <"$tmp/get" >"$tmp/report" 2>&1; then exit 1; fi
grep -q 'Could not verify the release list' "$tmp/report"
test ! -e "$widget"
mv "$tmp/good.sig" "$tmp/releases.sig"
chmod 644 "$tmp/releases.sig"
rm -f "$CURL_LOG" "$SYSTEMCTL_LOG"
"${runner[@]}" bash -s -- --user <"$tmp/get"
grep -Fx "https://github.com/Lucenx9/PlasmaPods/releases/download/$tag/$archive" "$CURL_LOG"
diff -r plasmoid "$widget"
grep -Fx -- '--user enable --now plasmapods-update.timer' "$SYSTEMCTL_LOG"
rm "$CURL_LOG"
"${runner[@]}" script -qec "bash < '$tmp/get'" /dev/null > "$tmp/banner"
grep -F 'AirPods for KDE Plasma' "$tmp/banner"
grep -Fx -- '--user start --no-block plasmapods-update.service' "$SYSTEMCTL_LOG"
test ! -s "$CURL_LOG"
# An incomplete per-user installation needs a repair with downgrade protection.
check_repair() {
    local file
    "${runner[@]}" rm "$@"
    "${runner[@]}" cp "$widget/metadata.json" "$HOME/previous.json"
    "${runner[@]}" sed -i 's/"Version": "[^"]*"/"Version": "99.0.0-beta.1"/' "$widget/metadata.json"
    if "${runner[@]}" bash <"$tmp/get"; then echo "Skipped downgrade guard for $*" >&2; exit 1; fi
    grep -Fq '"Version": "99.0.0-beta.1"' "$widget/metadata.json"
    "${runner[@]}" mv "$HOME/previous.json" "$widget/metadata.json"
    "${runner[@]}" bash <"$tmp/get"
    test -x "$HOME/.local/bin/plasmapods-update"
    for file in "$@"; do test -f "$file"; done
}
for missing in "$HOME"/.local/bin/plasmapods{,-cli,-update} \
    "$XDG_CONFIG_HOME"/systemd/user/plasmapods{,-update}.service "$XDG_DATA_HOME/plasmapods-update.gpg" \
    "$XDG_DATA_HOME/kglobalaccel/$id.desktop"; do
    check_repair "$missing"
done
cmp "packaging/$id.desktop" "$XDG_DATA_HOME/kglobalaccel/$id.desktop"
# Repair a lost timer even at the current version, preserving a previous opt-out.
repair_timer() {
    local timer="$XDG_CONFIG_HOME/systemd/user/plasmapods-update.timer"
    "${runner[@]}" rm "$timer"
    rm -f "$SYSTEMCTL_LOG"
    # Rehearse the interval before the first fixed archive reaches the signed list.
    sed "s/6c486e86a90d66c1785336efc99d2cb42408d3e5e6e9038cda31d213c6a98f5e/$digest/" "$tmp/get" > "$tmp/legacy-get"
    if "${runner[@]}" bash <"$tmp/legacy-get" >"$tmp/report" 2>&1; then exit 1; fi
    grep -Fq 'No valid PlasmaPods release available' "$tmp/report"
    test ! -e "$timer"
    test ! -s "$SYSTEMCTL_LOG"
    "${runner[@]}" bash <"$tmp/get"
    cmp packaging/plasmapods-update.timer "$timer"
    if grep -Fq 'plasmapods-update.timer' "$SYSTEMCTL_LOG"; then exit 1; fi
    "${runner[@]}" bash <"$tmp/get"
    grep -Fx -- '--user start --no-block plasmapods-update.service' "$SYSTEMCTL_LOG"
}
repair_timer
"${runner[@]}" truncate -s 0 "$widget/contents/ui/main.qml"
"${runner[@]}" bash <"$tmp/get"
cmp plasmoid/contents/ui/main.qml "$widget/contents/ui/main.qml"
# An empty updater still has its execute bit but cannot repair itself.
"${runner[@]}" truncate -s 0 "$HOME/.local/bin/plasmapods-update"
"${runner[@]}" bash <"$tmp/get"
cmp scripts/update "$HOME/.local/bin/plasmapods-update"
repair_certificate() {
    "${runner[@]}" truncate -s 0 "$XDG_DATA_HOME/plasmapods-update.gpg"
    "${runner[@]}" bash <"$tmp/get"
    cmp "$key" "$XDG_DATA_HOME/plasmapods-update.gpg"
}
repair_certificate
# An empty unit and a link to /dev/null both disable the service deliberately.
for unit in "$XDG_CONFIG_HOME"/systemd/user/plasmapods{.service,-update.service,-update.timer}; do
    "${runner[@]}" mv "$unit" "$unit.saved"
    "${runner[@]}" touch "$unit"
    for mask in empty link; do
        if [[ $mask == link ]]; then "${runner[@]}" ln -sf /dev/null "$unit"; fi
        rm -f "$CURL_LOG" "$SYSTEMCTL_LOG"
        if "${runner[@]}" bash <"$tmp/get" >"$tmp/report" 2>&1; then exit 1; fi
        grep -Fq "$unit" "$tmp/report"
        if "${runner[@]}" "$scripts/install" --prebuilt >"$tmp/report" 2>&1; then exit 1; fi
        grep -Fq "$unit" "$tmp/report"
        if [[ $mask == link ]]; then
            test -L "$unit"
            test "$unit" -ef /dev/null
        else
            test -f "$unit"
            test ! -s "$unit"
        fi
        test ! -s "$CURL_LOG"
        test ! -s "$SYSTEMCTL_LOG"
    done
    "${runner[@]}" mv -f "$unit.saved" "$unit"
done
"${runner[@]}" bash <"$tmp/get"
grep -Fx -- '--user start --no-block plasmapods-update.service' "$SYSTEMCTL_LOG"
# Losing both updater files must not turn a repair into a fresh install.
check_repair "$HOME/.local/bin/plasmapods-update" "$XDG_CONFIG_HOME/systemd/user/plasmapods-update.service"
# Beta 4 has no installed signing key to bootstrap an update.
"${runner[@]}" rm "$XDG_DATA_HOME/plasmapods-update.gpg"
"${runner[@]}" sed -i 's/"Version": "[^"]*"/"Version": "0.1.0-beta.4"/' "$widget/metadata.json"
rm "$SYSTEMCTL_LOG"
"${runner[@]}" bash <"$tmp/get"
grep -Fx -- '--user start --no-block plasmapods-update.service' "$SYSTEMCTL_LOG"
"${runner[@]}" rm "$HOME/.local/bin/plasmapods-update"
"${runner[@]}" bash <"$tmp/get"
diff -r plasmoid "$widget"
test -x "$HOME/.local/bin/plasmapods-update"
# Beta 2 must migrate without starting its old gh-dependent updater.
"${runner[@]}" sed -i 's/"Version": "[^"]*"/"Version": "0.1.0-beta.2"/' "$widget/metadata.json"
rm "$SYSTEMCTL_LOG"
"${runner[@]}" bash <"$tmp/get"
diff -r plasmoid "$widget"
grep -Fx -- '--user try-restart plasmapods.service' "$SYSTEMCTL_LOG"
if grep -q 'plasmapods-update' "$SYSTEMCTL_LOG"; then exit 1; fi
test ! -e "$GH_LOG"

# A stale update unit without its widget needs an install, not an update.
"${runner[@]}" mv "$widget" "$HOME/missing-widget"
"${runner[@]}" bash <"$tmp/get"
diff -r plasmoid "$widget"

# Run the actual Store entry point in a separate account. Re-running curl must
# request an update without adding the full widget.
(
    export HOME="$HOME/store"
    export XDG_CONFIG_HOME="$HOME/config" XDG_DATA_HOME="$HOME/data"
    "${runner[@]}" mkdir -p "$HOME"
    "${runner[@]}" bash "$tmp/get" --store user
    cmp plasmoid/metadata.json "$XDG_DATA_HOME/plasmapods-service.json"
    rm -f "$CURL_LOG" "$SYSTEMCTL_LOG"
    "${runner[@]}" bash <"$tmp/get"
    grep -Fx -- '--user start --no-block plasmapods-update.service' "$SYSTEMCTL_LOG"
    test ! -s "$CURL_LOG"
    repair_certificate
    repair_timer
    # The per-user service supplies the shortcuts even when the Store owns the widget.
    "${runner[@]}" truncate -s 0 "$XDG_DATA_HOME/kglobalaccel/$id.desktop"
    "${runner[@]}" bash <"$tmp/get"
    cmp "packaging/$id.desktop" "$XDG_DATA_HOME/kglobalaccel/$id.desktop"
    "${runner[@]}" rm "$HOME/.local/bin/plasmapods"
    "${runner[@]}" bash <"$tmp/get"
    test -x "$HOME/.local/bin/plasmapods"
    unit=$XDG_CONFIG_HOME/systemd/user/plasmapods-update.service
    "${runner[@]}" rm "$unit"
    "${runner[@]}" bash <"$tmp/get"
    cmp packaging/plasmapods-update.service "$unit"
    "${runner[@]}" rm "$HOME/.local/bin/plasmapods-update"
    "${runner[@]}" bash <"$tmp/get"
    test -x "$HOME/.local/bin/plasmapods-update"
    cmp plasmoid/metadata.json "$XDG_DATA_HOME/plasmapods-service.json"
    test ! -e "$XDG_DATA_HOME/plasma/plasmoids/$id"
)

# Model the Atomic desktop layout in a private root, when namespaces are available.
if command -v bwrap >/dev/null && bwrap --ro-bind / / /bin/true 2>/dev/null; then
    check_home() {
        bwrap --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib \
            --symlink usr/lib64 /lib64 --dir /var/home/test --dir /var/other/test \
            --symlink "$1" /home --ro-bind "$PWD/packaging/user-paths.sh" /paths \
            --setenv HOME /home/test --unsetenv XDG_CONFIG_HOME --unsetenv XDG_DATA_HOME \
            /bin/bash /paths
    }
    check_home var/home
    check_home /var/home
    if check_home var/other; then exit 1; fi
else
    echo "SKIP Atomic home layouts (bwrap or user namespaces unavailable)" >&2
fi
