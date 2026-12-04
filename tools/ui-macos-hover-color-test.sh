#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/SelectionLook.cpp app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/sketch/SketchOverlay.cpp tools/ui-scripts/hover-color.mitcad-ui tools/ui-scripts/selection-look.json
# Preferences › Display › Hover color on macOS (mitcad#3270, GitHub
# mitcad/Mitcad#1100): the shared input script of
# tools/ui-hover-color-test.sh through the real UI, where Preferences is
# the Settings window (no OK, a change saved as it is made): the hover in
# the default magenta #e040e0 at the start; Hover color #20c040 chosen in
# the Settings window's Display pane, saved and the view's hover styles in
# it, the selection's settings unchanged; the block's top face and top
# edge then hovered (the log's "Idle hover:"), the edge selected in the
# selection blue; in sketch mode the line and its start point under the
# pointer painted in #20c040, the line selected in the selection blue.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-hover-color-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/selection-look.json" --save "$MITCAD_TEST_WORK/hover-color.mitcad" || exit 1
# The shared script. The color dialog's HTML field is focused by its name:
# macOS has no Alt mnemonics, so the label's Alt+H reaches no field there.
script=$UI_OUT/hover-color.mitcad-ui
awk '/^key alt\+h$/ { print "focus-widget qt_colorname_lineedit"; next }
  { print }' \
  "$here/ui-scripts/hover-color.mitcad-ui" > "$script" || exit 1
# Preferences is the Settings window here (no OK): Cmd+W closes it, as in
# ui-macos-selection-look-test.sh. --no-native-dialogs: the Qt color dialog
# with its HTML field, which the script types into (the system's color
# panel has none).
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
export MITCAD_TEST_HOVER_BEFORE='#e040e0' MITCAD_TEST_HOVER_AFTER='#20c040'
MITCAD_TEST_INPUT=$script MITCAD_TEST_STEP_MS=100 \
  ui_run_app hover-color --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/hover-color.mitcad"
ui_expect_log '^View hover color: #e040e0 \(faces, edges and vertices #e040e0, sketch points #e040e0\)$' \
  'the hover in the default magenta at the start'
ui_expect_log '^Preferences: hover color #20c040$' 'Hover color saved from the Settings window'
ui_expect_log '^View hover color: #20c040 \(faces, edges and vertices #20c040, sketch points #20c040\)$' \
  "the view's hover styles in the chosen color"
ui_expect_log '^Sketch overlay hover: p[0-9]+ in #20c040$' "sketch mode's hovered point in the chosen color"
ui_expect_log '^Idle hover: edge E[{]F1:side1[|]F1:top[}] of F1[.]b0$' 'the top edge hovered'
ui_expect_log '^TestDriver: done' 'the edge, the sketch line and its point hovered, selected in the selection blue'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: hover color on macOS'
