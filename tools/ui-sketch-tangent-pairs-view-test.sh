#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SymbolHover.cpp app/sketch/SymbolHover.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchOverlay.hpp app/sketch/SketchController.cpp app/sketch/SketchHoverReveal.cpp
# check-all sources: app/sketch/HoverReveal.cpp app/sketch/GlyphRows.cpp app/sketch/SymbolFilter.cpp
# check-all sources: app/sketch/PaletteSymbolFilter.cpp app/framework/TestDriverSketch.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-pairs-view.mitcad-ui tools/ui-scripts/sketch-tangent-pairs-view.json
# The symbols of a Tangent between two curves (mitcad#5894) as the view and
# the sketch around them change (mitcad#6164): the shared input script
# tools/ui-scripts/sketch-tangent-pairs-view.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-tangent-pairs-view.json), in the
# Floating and the Docked layout:
#   - the Sketch Palette's Filter without Tangent leaves the symbols out,
#     also at a rest on a curve, and brings the same ones back;
#   - after the wheel in and out the four symbols of the two Tangents lie
#     beside their own curves and pick their own Tangent;
#   - an arc's crowded row is its compact mark, whose rest shows both
#     Tangents, each hovered and picked as its own pair;
#   - a Tangent added between two circles that each show another active
#     Tangent's symbol keeps both of its own;
#   - saved, closed and opened again in the application, every symbol is
#     beside its curve and the added Tangent is picked beside both circles.
# The picks, hovers, Delete and Undo of the symbols themselves are
# tools/ui-sketch-tangent-pairs-test.sh's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-tangent-pairs-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-sketch-tangent-pairs-view${UI_PASS_SUFFIX-}
mkdir -p "$work/floating" "$work/docked"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
# A rest of 1.5 s and a linger of 5 s: a loaded machine's steps stay in
# time, and the pointer goes from the mark to the symbols within the linger.
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-tangent-pairs-view.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-tangent-pairs-view.json" --save "$work/tangent-pairs-view.mitcad" || exit 1

# run_layout name chrome: the input script in that layout, on a copy of the
# design of its own (the script saves it).
run_layout() {
  echo "--- $1"
  export MITCAD_TEST_WORK=$work/$2
  cp "$work/tangent-pairs-view.mitcad" "$MITCAD_TEST_WORK/tangent-pairs-view.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$MITCAD_TEST_WORK/tangent-pairs-view.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch tangent pairs view driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Sketch symbol filter: on; hidden: tangent; ' "$1: the Filter left Tangent out and took it back"
  ui_expect_log 'Sketch compact row of c4 unfolded: k11 k12' "$1: a rest on the arc's compact mark shows both Tangents"
  ui_expect_log ' on c16, c21' "$1: a third Tangent between two circles that each show another's symbol"
  ui_expect_log 'TestDriver: done' "$1: the symbols after the zoom, in the crowded row and after reopening"
}

ui_start_display
run_layout 'Floating' floating
if ui_layout_part docked; then
  run_layout 'Docked' docked
fi
ui_finish 'UI sketch tangent pairs view'
