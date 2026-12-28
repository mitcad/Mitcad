#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/SelectionLook.cpp app/view/SelectionLook.hpp
# check-all sources: app/view/ViewController.cpp app/MainWindow.cpp app/MainWindowSelection.cpp app/framework/Theme.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/hover-color.mitcad-ui tools/ui-scripts/selection-look.json
# Preferences › Appearance › Hover color (mitcad#3270, GitHub
# mitcad/Mitcad#1100) through the real UI, the input script
# tools/ui-scripts/hover-color.mitcad-ui (also run by
# tools/ui-macos-hover-color-test.sh) on a design that mitcad-cli makes
# (tools/ui-scripts/selection-look.json):
#   - the Floating layout on a fresh profile: the hover in the default
#     magenta #e040e0 at the start; Hover color #20c040 chosen, saved, the
#     view's hover styles in it (read back from OCCT), the selection's
#     settings unchanged; the block's top face and top edge then hovered
#     (the log's "Idle hover:"; the view's frame is not grabbed, which
#     would end the hover), the edge selected in the selection blue; in
#     sketch mode the line and its
#     start point under the pointer painted in it, the line selected in the
#     selection blue;
#   - the Docked layout, the app started again on the same settings: the
#     hover in #20c040 at the start (the choice survives the restart), then
#     #c06000 chosen and checked as above.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hover-color-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-hover-color${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_INPUT=$here/ui-scripts/hover-color.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/selection-look.json" --save "$work/hover-color.mitcad" || exit 1

# run_layout chrome before after: the script in that layout, the hover in
# <before> at the start, <after> chosen.
run_layout() {
  echo "--- the $1 layout: the hover in $2, then $3 chosen"
  export MITCAD_TEST_HOVER_BEFORE=$2 MITCAD_TEST_HOVER_AFTER=$3
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/hover-color.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "hover color driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log "View hover color: $2 (faces, edges and vertices $2, sketch points $2)" "$1: the hover in $2 at the start"
  ui_expect_log "Preferences: hover color $3" "$1: Hover color saved"
  ui_expect_log "View hover color: $3 (faces, edges and vertices $3, sketch points $3)" "$1: the view's hover styles in $3"
  # The top face and edge hovered after the change, with the styles above.
  ui_expect_log "Idle hover: face F1:top of F1.b0" "$1: the top face hovered"
  ui_expect_log "Idle hover: edge E{F1:side1|F1:top} of F1.b0" "$1: the top edge hovered"
  ui_expect_log "Sketch overlay hover color: $3" "$1: sketch mode's overlay paints the hover in $3"
  ui_expect_log 'TestDriver: done' "$1: the edge, the sketch line and its point hovered in $3, selected in the selection blue"
}

ui_start_display
run_layout floating '#e040e0' '#20c040'
if ui_layout_part docked; then
  run_layout docked '#20c040' '#c06000'
fi
ui_finish 'UI hover color'
