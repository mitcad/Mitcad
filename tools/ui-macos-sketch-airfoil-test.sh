#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchAirfoilCommands.cpp app/commands/AirfoilInputs.cpp app/sketch app/MainWindow.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp core/sketch core/model-api/src/sketch_airfoils.rs
# check-all sources: core/model-api/src/airfoil_profile.rs tools/cli tools/ui-scripts/sketch-airfoil.mitcad-ui tools/ui-scripts/sketch-airfoil.json
# Airfoil and Edit Airfoil (mitcad#6184) in the Qt frontend on macOS: the
# shared steps tools/ui-scripts/sketch-airfoil.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/sketch-airfoil.json), in the Floating
# and the Docked layout, as tools/ui-sketch-airfoil-test.sh (Linux) and
# tools/ui-windows-sketch-airfoil-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-airfoil-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-airfoil}"
UI_TIMEOUT=180
for chrome in floating docked; do
  export MITCAD_TEST_WORK=$UI_OUT/files-$chrome
  mkdir -p "$MITCAD_TEST_WORK"
  "$cli" run "$here/ui-scripts/sketch-airfoil.json" --save "$MITCAD_TEST_WORK/airfoil.mitcad" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
    "$here/ui-scripts/sketch-airfoil.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
  MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
    ui_run_app "sketch-airfoil-$chrome" --ui=qt --no-recovery --no-mcp "--chrome=$chrome" \
    --open "$MITCAD_TEST_WORK/airfoil.mitcad"
  ui_expect_log 'TestDriver: done' "$chrome: an airfoil made of named values, followed, reopened and edited"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch Airfoil and Edit Airfoil; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch Airfoil and Edit Airfoil; evidence in $UI_OUT"
