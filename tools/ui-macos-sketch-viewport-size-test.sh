#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp tools/cli
# check-all sources: tools/ui-scripts/sketch-viewport-size.mitcad-ui tools/ui-scripts/sketch-viewport-size-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-viewport-size.json tools/ui-scripts/sketch-viewport-size-inch.json
# Preferences › Sketch › Show viewport size (mitcad#3234, GitHub
# mitcad/Mitcad#888) in the Qt frontend on macOS, where Preferences is the
# Settings window: the shared steps of tools/ui-sketch-viewport-size-test.sh
# (Linux) on the designs mitcad-cli makes. First start, Floating, a fresh
# profile (tools/ui-scripts/sketch-viewport-size.mitcad-ui): off by default;
# on, the view's width and height at its scale, following zoom, resize and
# projection. Second start, Docked, the design in inches
# (sketch-viewport-size-restart.mitcad-ui): kept, in inches, then off.
# Usage: bash tools/ui-macos-sketch-viewport-size-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-viewport-size}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-viewport-size.json" --save "$MITCAD_TEST_WORK/size.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
"$cli" run "$here/ui-scripts/sketch-viewport-size-inch.json" --save "$MITCAD_TEST_WORK/size-inch.mitcad" \
  >> "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=240

echo "=== First start, Floating"
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-viewport-size.mitcad-ui \
  ui_run_app sketch-viewport-size --ui=qt --chrome=floating --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/size.mitcad"
ui_expect_log 'Preferences: show viewport size on' 'the preference turned on in the Settings window'
ui_expect_log 'mm at the target depth' 'Perspective: the size at the target depth'
ui_expect_log 'TestDriver: done' 'off by default; on: the view size at its scale, following zoom, resize and projection'
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed (first start)'
ui_expect_no_log 'OCCT view event failed:' 'no OCCT view event failed (first start)'

echo "=== Second start, Docked, the design in inches"
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-viewport-size-restart.mitcad-ui \
  ui_run_app sketch-viewport-size-restart --ui=qt --chrome=docked --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/size-inch.mitcad"
ui_expect_log 'Preferences: show viewport size off' 'the preference turned off'
ui_expect_log 'TestDriver: done' 'kept across the restart, in inches, Docked; off takes its row away'
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed (second start)'
ui_expect_no_log 'OCCT view event failed:' 'no OCCT view event failed (second start)'
# The shown inches are the extent in mm over 25.4 (to the 0.01 in shown).
inch=$(grep "^Sketch viewport size 'view [0-9.]* .* [0-9.]* in' at " "$UI_LOG_FILE" | tail -1 |
  sed -n "s/^Sketch viewport size 'view \([0-9.]*\) [^ ]* \([0-9.]*\) in' at .*, extent \([0-9.]*\) x \([0-9.]*\) mm .*/\1 \2 \3 \4/p")
if [ -n "$inch" ] && echo "$inch" | awk '{
     dw = $1 - $3 / 25.4; dh = $2 - $4 / 25.4
     exit !(dw <= 0.006 && dw >= -0.006 && dh <= 0.006 && dh >= -0.006) }'; then
  ui_pass "the inches shown are the extent in mm ($inch)"
else
  ui_fail "the viewport size in inches is not the extent in mm: '${inch:-none logged}'"
fi
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch viewport size; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch viewport size; evidence in $UI_OUT"
