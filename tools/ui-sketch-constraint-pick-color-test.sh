#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/view/SelectionLook.cpp
# check-all sources: app/view/ViewController.cpp app/framework/Theme.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-constraint-pick-color.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-constraint-pick-color.json
# A geometric constraint's accepted picks in Preferences › Display ›
# Selection color (mitcad#3648, GitHub mitcad/Mitcad#1243), the shared
# input script tools/ui-scripts/sketch-constraint-pick-color.mitcad-ui
# (also run by tools/ui-macos-sketch-constraint-pick-color-test.sh) on a
# design that mitcad-cli makes
# (tools/ui-scripts/sketch-constraint-pick-color.json):
#   - the Floating layout on a fresh profile with the reporter's Selection
#     color #00ffff on the Light Background: Tangent's construction arc,
#     carried in from the selection and clicked, in cyan, the construction
#     line under the pointer in the Hover color's magenta #e040e0, the
#     picks cleared by Esc and when the Tangent is added; Parallel's first
#     line in cyan, the second hovered in magenta; Sketch Dimension's pick
#     in the command input's green #2ca02c as before;
#   - the Docked layout, the app started again on the same settings, with
#     Selection color #ffb000 on the Dark Background, checked as above.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-constraint-pick-color-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-sketch-constraint-pick-color${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
export MITCAD_TEST_INPUT=$work/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-constraint-pick-color.mitcad-ui" > "$MITCAD_TEST_INPUT"

# run_layout chrome selection background setting: the script in that
# layout, <selection> chosen as the Selection color, on the <background>
# view background, which saves view/background <setting>.
run_layout() {
  echo "--- the $1 layout: Selection color $2 on the $3 background"
  export MITCAD_TEST_SELECTION=$2 MITCAD_TEST_BACKGROUND=$3 MITCAD_TEST_BACKGROUND_SETTING=$4
  "$cli" run "$here/ui-scripts/sketch-constraint-pick-color.json" --save "$work/pick-color-$1.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/pick-color-$1.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "constraint pick color driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Preferences: selection color $2, line width normal" "$1: Selection color $2 saved"
  ui_expect_log "Tangent takes the selection as its picks: " "$1: the selected arc is Tangent's first pick"
  ui_expect_log "Added constraint tangent " "$1: the Tangent added from two clicks"
  ui_expect_log "Added constraint parallel " "$1: the Parallel added in stages"
  ui_expect_log 'TestDriver: done' \
    "$1: constraint picks in $2, the pending pick in #e040e0, Sketch Dimension's pick in #2ca02c"
}

ui_start_display
run_layout floating '#00ffff' light 1
if ui_layout_part docked; then
  run_layout docked '#ffb000' dark 3
fi
ui_finish 'UI sketch constraint pick color'
