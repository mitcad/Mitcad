#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/view/SelectionLook.cpp app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-constraint-pick-color.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-constraint-pick-color.json
# A geometric constraint's accepted picks in Preferences › Display ›
# Selection color on macOS (mitcad#3648, GitHub mitcad/Mitcad#1243): the
# shared input script of tools/ui-sketch-constraint-pick-color-test.sh
# through the real UI, where Preferences is the Settings window (no OK, a
# change saved as it is made): the reporter's Selection color #00ffff
# chosen in the Settings window's Display pane, then on the Dark
# Background Tangent's construction arc, carried in from the selection and
# clicked, in cyan, the construction line under the pointer in the Hover
# color's magenta #e040e0, the picks cleared by Esc and when the Tangent is
# added; Parallel's first line in cyan, the second hovered in magenta;
# Sketch Dimension's pick in the command input's green #2ca02c as before.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-sketch-constraint-pick-color-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-constraint-pick-color.json" --save "$MITCAD_TEST_WORK/pick-color.mitcad" || exit 1
# The shared script. The color dialog's HTML field is focused by its name:
# macOS has no Alt mnemonics, so the label's Alt+H reaches no field there
# (as in ui-macos-hover-color-test.sh).
script=$MITCAD_TEST_WORK/workflow.mitcad-ui
sed -e "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  -e 's/^key alt+h$/focus-widget qt_colorname_lineedit/' \
  "$here/ui-scripts/sketch-constraint-pick-color.mitcad-ui" > "$script" || exit 1
# Preferences is the Settings window here (no OK): Cmd+W closes it.
# --no-native-dialogs: the Qt color dialog with its HTML field, which the
# script types into (the system's color panel has none).
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
export MITCAD_TEST_SELECTION='#00ffff' MITCAD_TEST_BACKGROUND=dark MITCAD_TEST_BACKGROUND_SETTING=3
MITCAD_TEST_INPUT=$script MITCAD_TEST_STEP_MS=100 \
  ui_run_app sketch-constraint-pick-color --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$MITCAD_TEST_WORK/pick-color.mitcad"
ui_expect_log '^Preferences: selection color #00ffff, line width normal$' \
  'Selection color saved from the Settings window'
ui_expect_log '^Sketch overlay picks: c[0-9]+ in #00ffff$' "Tangent's and Parallel's picks in the Selection color"
ui_expect_log '^Sketch overlay hover: c[0-9]+ in #e040e0$' 'the pending pick in the Hover color'
ui_expect_log '^Sketch overlay picks: c[0-9]+ in #2ca02c$' "Sketch Dimension's pick in the command input's green"
ui_expect_log '^TestDriver: done' 'constraint picks, the pending pick and Sketch Dimension in their colors'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: sketch constraint pick color on macOS'
