#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SymbolHover.cpp app/sketch/SymbolHover.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchOverlay.hpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchReveal.cpp app/sketch/SketchHoverReveal.cpp app/sketch/GlyphRows.cpp
# check-all sources: app/framework/TestDriverSketch.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-symbol-hover.mitcad-ui tools/ui-scripts/sketch-symbol-hover.json
# check-all sources: tools/ui-scripts/sketch-symbol-hover-rows.mitcad-ui tools/ui-scripts/sketch-compact-row.json
# The geometry of a hovered constraint symbol (mitcad#5820, GitHub
# mitcad/Mitcad#1821) through the real UI, in two runs of the app on
# designs that mitcad-cli makes:
#   - tools/ui-scripts/sketch-symbol-hover-rows.mitcad-ui on
#     tools/ui-scripts/sketch-compact-row.json: a compact mark shows the
#     geometry of the one symbol it is drawn as, never its row's union; the
#     unfolded row's symbols and an expanded row's each show their own, a
#     Fix symbol its point;
#   - tools/ui-scripts/sketch-symbol-hover.mitcad-ui on
#     tools/ui-scripts/sketch-symbol-hover.json (the reported case): with
#     Hover color #20a0f0 chosen, either Tangent symbol shows the circle and
#     the vertical line, Vertical the line alone, each Coincident the
#     crossing point and its own line, swapped without leftovers; a Fix
#     symbol its point, a joint's symbol the shared point and both curves;
#     nothing off the symbols or out of the view; a symbol the hover reveals
#     while A hides them shows its geometry too; the selection and the undo
#     history stay as they were.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-symbol-hover-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-sketch-symbol-hover
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
# A rest of 1.5 s and a linger of 5 s: a loaded machine's steps stay in
# time, and the pointer goes on from a curve to its revealed symbols.
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000
"$cli" run "$here/ui-scripts/sketch-compact-row.json" --save "$work/rows.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-symbol-hover.json" --save "$work/symbols.mitcad" || exit 1

# run_script name script document: the input script on the document.
run_script() {
  echo "--- $1"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --open "$work/$3"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch symbol hover driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
}

ui_start_display
run_script 'compact and expanded rows' sketch-symbol-hover-rows.mitcad-ui rows.mitcad
ui_expect_log 'Sketch compact row of p3 unfolded: k9 k10 p3' 'a rest on the compact mark unfolds the row'
ui_expect_log 'Sketch symbol hover: k10 shows p3 p5 in #' 'an unfolded symbol shows its own geometry'
ui_expect_log 'Sketch symbol hover: p3 shows p3 in #' "an unfolded Fix symbol shows its point"
ui_expect_log 'Sketch symbol hover: k15 shows p11 p13 in #' "an expanded row's symbol shows its own geometry"
ui_expect_log 'TestDriver: done' 'the symbols of a compact and an expanded row'

run_script 'the reported case' sketch-symbol-hover.mitcad-ui symbols.mitcad
ui_expect_log 'Sketch symbol hover: k18 shows c7 c5 in #20a0f0' 'Tangent shows the circle and the vertical line'
ui_expect_log 'Sketch symbol hover: k17 shows c5 in #20a0f0' 'Vertical shows the vertical line alone'
ui_expect_log 'Sketch symbol hover: k19 shows p11 c5 in #20a0f0' 'a Coincident shows the point and its own line'
ui_expect_log 'Sketch symbol hover: k20 shows p11 c10 in #20a0f0' 'the other Coincident swaps the line'
ui_expect_log 'Sketch symbol hover: p21 shows p21 in #20a0f0' 'a Fix symbol shows its point'
ui_expect_log 'Sketch symbol hover: joint:p14 shows p14 c13 c15 in #20a0f0' "a joint's symbol shows the point and its curves"
ui_expect_log 'TestDriver: done' 'the reported case, a Fix symbol, a joint and a revealed symbol'
ui_finish 'UI sketch symbol hover'
