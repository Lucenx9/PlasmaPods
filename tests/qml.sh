#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Qt Quick Test grabs logical-sized crops of the device-pixel buffer.
unset QT_SCREEN_SCALE_FACTORS
export QT_SCALE_FACTOR=1 QT_FONT_DPI=96 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software

# Validate the whole selection before starting any demos.
declare -A selected=()
for file; do
    if [[ ! $file =~ ^tests/qml/tst_[^/]+\.qml$ || ! -f $file ]]; then
        echo "Expected a widget test such as tests/qml/tst_lid.qml, got $file" >&2
        exit 2
    fi
    selected[$file]=1
done

# Run independent files together, each with its own bus, demo and log.
logs=$(mktemp -d)
trap 'cat "$logs"/*; rm -rf -- "$logs"' EXIT
runner=$(cat <<'TEST'
exec >"$(mktemp "$0/${1##*/}.XXXXXXXX")" 2>&1
target/debug/plasmapods --demo A3048 A2096 A3454 &
trap "kill $! 2>/dev/null || true" EXIT
"${QMLTESTRUNNER:-/usr/lib/qt6/bin/qmltestrunner}" -input "$1"
TEST
)
run_files() {
    QT_QUICK_CONTROLS_STYLE=$1 xargs -r -0 -n1 -P3 dbus-run-session --config-file=tests/session.conf -- \
        bash -euo pipefail -c "$runner" "$logs"
}
if (( $# )); then
    printf '%s\0' "$@" | run_files Fusion
else
    find -L tests/qml -type f -name 'tst_*.qml' -print0 | sort -z | run_files Fusion
fi

# Plasma handles the wheel and paints picker text itself.
for file in tests/qml/tst_{wheel,pairtitle,panelbutton,panelcontrols}.qml; do
    if (( $# == 0 )) || [[ -v selected[$file] ]]; then
        printf '%s\0' "$file"
    fi
done | run_files org.kde.desktop
