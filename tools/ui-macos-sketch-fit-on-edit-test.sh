#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/SettingsTransfer.cpp app/MainWindow.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp tools/cli
# check-all sources: tools/ui-scripts/sketch-fit-on-edit.mitcad-ui tools/ui-scripts/sketch-fit-on-edit-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-fit-on-edit.json
# Preferences › Sketch › Apply Fit on sketch edit and Fit zoom (mitcad#3214,
# GitHub mitcad/Mitcad#793) in the Qt frontend on macOS, where Preferences
# is the Settings window: the shared steps of
# tools/ui-sketch-fit-on-edit-test.sh (Linux) on the design mitcad-cli makes
# (tools/ui-scripts/sketch-fit-on-edit.json). First start, Floating, a
# fresh profile (tools/ui-scripts/sketch-fit-on-edit.mitcad-ui): off, no
# fit; on, Edit Sketch frames the sketch as Fit does (also an isolated
# body), Fit zoom 200 % zooms in about the fitted centre, Finish Sketch puts
# back the view. Second start, Docked, the same settings
# (sketch-fit-on-edit-restart.mitcad-ui): kept, the framing as Fit's,
# Restore Defaults back to off and 100 %.
# Usage: bash tools/ui-macos-sketch-fit-on-edit-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-fit-on-edit}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-fit-on-edit.json" --save "$MITCAD_TEST_WORK/fit.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=240

echo "=== First start, Floating"
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-fit-on-edit.mitcad-ui \
  ui_run_app sketch-fit-on-edit --ui=qt --chrome=floating --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/fit.mitcad"
ui_expect_log 'Preferences: apply Fit on sketch edit on' 'the preference turned on in the Settings window'
ui_expect_log 'Sketch edit: view fitted \(zoom 100%\)' 'Edit Sketch framed the sketch as Fit does'
ui_expect_log 'Fit: the isolated bodies' 'an isolated body framed'
ui_expect_log 'Preferences: fit zoom 200%' 'Fit zoom set to 200 %'
ui_expect_log 'Sketch edit: view fitted \(zoom 200%\)' 'the fitted view zoomed in'
ui_expect_log 'TestDriver: done' 'off: no fit; on: the framing of Fit, zoomed by Fit zoom; the view restored'
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed (first start)'
ui_expect_no_log 'OCCT view event failed:' 'no OCCT view event failed (first start)'

echo "=== Second start, Docked"
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-fit-on-edit-restart.mitcad-ui \
  ui_run_app sketch-fit-on-edit-restart --ui=qt --chrome=docked --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/fit.mitcad"
ui_expect_log 'Preferences: fit zoom 100%' 'the kept 200 % set back to 100 %'
ui_expect_log 'Preferences: restore defaults, current group: sketch' 'Restore Defaults of the Sketch page'
ui_expect_log 'TestDriver: done' 'kept across the restart, the framing of Fit Docked, the defaults restored'
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed (second start)'
ui_expect_no_log 'OCCT view event failed:' 'no OCCT view event failed (second start)'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch fit on edit; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch fit on edit; evidence in $UI_OUT"
