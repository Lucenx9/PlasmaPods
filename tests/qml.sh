#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
exec dbus-run-session -- bash -euo pipefail -s <<'TEST'
target/debug/plasmapods --demo A3048 A2096 A3454 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
# Qt Quick Test grabs logical-sized crops of the device-pixel buffer.
unset QT_SCREEN_SCALE_FACTORS
export QT_SCALE_FACTOR=1 QT_FONT_DPI=96
QT_QUICK_CONTROLS_STYLE=Fusion QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software /usr/lib/qt6/bin/qmltestrunner -input tests/qml
TEST
