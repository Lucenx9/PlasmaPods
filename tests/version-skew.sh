#!/bin/bash
# Compare the live development demo and the ADR-0002 Beta 5 demo in both directions.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# != 1 || ! -x $1 ]]; then
    echo "Usage: bash tests/version-skew.sh /path/to/beta-5/plasmapods" >&2
    exit 2
fi
legacy=$(realpath "$1")
runner=${QMLTESTRUNNER:-/usr/lib/qt6/bin/qmltestrunner}
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/legacy" "$tmp/current"
git archive v0.1.0-beta.5 plasmoid | tar -x -C "$tmp/legacy"
ln -s "$tmp/legacy/plasmoid" "$tmp/legacy/widget"
ln -s "$PWD/plasmoid" "$tmp/current/widget"
cp tests/qml-version-skew/tst_widget.qml "$tmp/legacy/"
cp tests/qml-version-skew/tst_widget.qml "$tmp/current/"

export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QUICK_CONTROLS_STYLE=Fusion
run_pair() {
    local widget=$1 daemon=$2
    echo "Widget: $widget, service: $daemon"
    mkdir "$tmp/$widget/runtime"
    HOME="$tmp/$widget" XDG_CONFIG_HOME="$tmp/$widget/config" XDG_STATE_HOME="$tmp/$widget/state" \
        XDG_RUNTIME_DIR="$tmp/$widget/runtime" \
        dbus-run-session --config-file=tests/session.conf -- bash -euc '
            export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
            export PIPEWIRE_REMOTE="$XDG_RUNTIME_DIR/no-pipewire" PULSE_SERVER="unix:$XDG_RUNTIME_DIR/no-pulse"
            "$1" --demo A3048 &
            pid=$!
            cleanup() { kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; }
            trap cleanup EXIT
            "$2" -input "$3"
        ' compatibility "$daemon" "$runner" "$tmp/$widget/tst_widget.qml"
}
run_pair legacy "$PWD/target/debug/plasmapods"
run_pair current "$legacy"
