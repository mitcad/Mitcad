#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/AppSettings.cpp app/framework/AppSettings.hpp app/framework/DocumentSession.cpp
# check-all sources: app/view/ViewController.cpp app/browser/UnitsDialog.cpp app/browser/BrowserController.cpp
# check-all sources: app/sketch/SketchLengthText.hpp app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/MainWindow.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: core/model/src/document/sketch_length_decimals.rs core/model/src/file/v2.rs
# check-all sources: core/model-api/src/lib.rs core/ffi/src/lib.rs
# check-all sources: tools/ui-scripts/sketch-display-defaults-preferences.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-display-defaults-design.mitcad-ui
# New-design sketch display (mitcad#3618, cloud reports #1256 and #1301),
# through the real UI on a fresh profile. First start
# (tools/ui-scripts/sketch-display-defaults-preferences.mitcad-ui): the
# untitled design starts with four fixed places; Preferences › General's
# Default sketch length decimal places set to 2 for mm and 4 for in, each
# shown again with its unit and both kept when Preferences opens again;
# Preferences › Sketch's Trim trailing zeros from sketch lengths, Sketch
# angle decimal places 2 and Trim trailing zeros from sketch angles; the
# open design keeps its own. MitCad started again
# (tools/ui-scripts/sketch-display-defaults-design.mitcad-ui): the
# untitled design takes the preferences as its own, a sketch made in it
# reads 25, 12.5, 12.26 and 30.25°; the Units dialog turns trimming off
# and the angles to three places in one undo step (25.00, 12.50, 12.26,
# 30.250°), and Undo takes it back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-display-defaults-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-display-defaults.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog

# run_script name: MitCad on its untitled design with the input script
# tools/ui-scripts/<name>.mitcad-ui, until the script ends.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1 driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

ui_start_display
run_script sketch-display-defaults-preferences
ui_expect_log 'Preferences: default sketch length decimal places 2 mm, 4 in' 'each unit kept with its places'
ui_expect_log 'Preferences: trim trailing zeros from sketch lengths on, sketch angle decimal places 2, trim trailing zeros from sketch angles on' \
  'trailing zeros and the angles saved'
ui_expect_log 'TestDriver: done' 'the preferences set, the open design unchanged'

run_script sketch-display-defaults-design
UI_MARK=0
ui_expect_log 'New design sketch display: {"sketch_angle_decimals":2,"sketch_angle_trim":true,"sketch_length_decimals":{"in":4,"mm":2},"sketch_length_trim":true}' \
  'the untitled design takes the preferences'
ui_expect_log 'Units: trim lengths off, sketch angle decimal places 3, trim angles off' 'the design changed alone'
ui_expect_log 'Undo: Sketch Decimal Places' 'one undo step'
ui_expect_log 'TestDriver: done' 'the new design sketch display'
ui_finish 'UI new-design sketch display'
