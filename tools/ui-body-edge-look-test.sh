#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyEdgeLook.cpp app/view/BodyEdgeLook.hpp
# check-all sources: app/view/ViewController.cpp app/MainWindow.cpp app/framework/Theme.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewPixels.cpp tools/cli
# check-all sources: tools/ui-scripts/body-edge-look.mitcad-ui tools/ui-scripts/selection-look.json
# check-all sources: tools/ui-scripts/body-edge-wireframe.mitcad-ui tools/ui-scripts/body-edge-wireframe.json
# check-all sources: tools/ui-scripts/body-edge-wireframe-restart.mitcad-ui app/view/PreferencesRestore.cpp
# check-all sources: app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp
# Preferences › 3D View › Body edge color and Body edge width (mitcad#3839,
# GitHub mitcad/Mitcad#1235) through the real UI, the input script
# tools/ui-scripts/body-edge-look.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/selection-look.json):
#   - the Floating layout on a fresh profile: the plain edges in the Edge
#     role's color and Thin at the start, the block's top edge measured in
#     the view's frame; Body edge color #202020 and Thick chosen, saved,
#     the view's edges in them, the top edge wider than before (by more
#     than the half pixel view-line-width asks, which Medium's 1.5 pixels
#     at ratio 1 do not reach); in sketch mode the bodies in the default
#     look, the chosen one again after Finish Sketch;
#   - the Docked layout, the app started again on the same settings: the
#     edges in #202020 and Thick at the start, the top edge as wide (the
#     choice survives the restart), then #000060 and Medium chosen and
#     checked as above, its width at least Medium's.
# Then Ignore body appearances in wireframe styles (mitcad#5819, GitHub
# mitcad/Mitcad#1819) on tools/ui-scripts/body-edge-wireframe.json (a
# drilled block in a dark appearance, a cylinder and a transparent block
# at Default, a component's block in a pale appearance placed twice):
#   - Floating (tools/ui-scripts/body-edge-wireframe.mitcad-ui): off, the
#     colored bodies' wireframe edges in their appearances' darker colors;
#     on, every body's edges in #000060 in Wireframe, Wireframe with Hidden
#     Edges and Wireframe with Visible Edges Only; Component Colors keeps
#     its palette while on; turned off and on again from a second design
#     window, the first window's bodies follow;
#   - Docked, started again (body-edge-wireframe-restart.mitcad-ui): still
#     on; 3D View's Restore Defaults turns it off.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-body-edge-look-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-body-edge-look
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_INPUT=$here/ui-scripts/body-edge-look.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/selection-look.json" --save "$work/body-edge-look.mitcad" || exit 1

# run_layout chrome before before-px color width width-id after-px narrower:
# the script in that layout, the edges in <before> (a regular expression)
# at the start, <color> and <width> chosen; the top edge then wider than
# the script's variable <narrower> (before, or none: no comparison).
run_layout() {
  echo "--- the $1 layout: the edges in $2, then $4 and $5 chosen"
  export MITCAD_TEST_EDGES_BEFORE=$2 MITCAD_TEST_EDGES_BEFORE_PX=$3 MITCAD_TEST_EDGE_COLOR=$4
  export MITCAD_TEST_EDGE_WIDTH=$5 MITCAD_TEST_EDGE_WIDTH_ID=$6 MITCAD_TEST_EDGES_AFTER_PX=$7
  export MITCAD_TEST_EDGES_NARROWER=$8
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/body-edge-look.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "body edge look driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Preferences: body edges color $4, width $6" "$1: Body edge color and width saved"
  ui_expect_log "View body edges: color $4, width $6 (" "$1: the view's edges in $4, $6"
  ui_expect_log "; the bodies under the sketch in the default look" "$1: the bodies under the sketch in the default look"
  ui_expect_log 'TestDriver: done' "$1: the top edge wider in the chosen look, the default look under the sketch"
}

ui_start_display
run_layout floating 'color #[0-9a-f]{6}, width thin' 1 '#202020' Thick thick 2 before
run_layout docked 'color #202020, width thick' 2 '#000060' Medium medium 1.5 none

# run_wireframe chrome script: Ignore body appearances in wireframe styles
# (mitcad#5819) in that layout, on the settings the runs above left
# (#000060, Medium).
"$cli" run "$here/ui-scripts/body-edge-wireframe.json" --save "$work/body-edge-wireframe.mitcad" || exit 1
run_wireframe() {
  echo "--- the $1 layout: $2"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  export MITCAD_TEST_EDGE_COLOR='#000060' MITCAD_TEST_EDGE_HEX=000060 MITCAD_TEST_EDGE_WIDTH_ID=medium
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/body-edge-wireframe.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "body edge wireframe driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1, $2)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: $2 done"
}
run_wireframe floating body-edge-wireframe.mitcad-ui
ui_expect_log "Preferences: body edges color #000060, width medium, appearances ignored in wireframe" \
  "floating: Ignore body appearances in wireframe styles saved on"
run_wireframe docked body-edge-wireframe-restart.mitcad-ui
ui_expect_log "Preferences: restore defaults, current group: view3d" "docked: 3D View's Restore Defaults"
ui_finish 'UI body edge look'
