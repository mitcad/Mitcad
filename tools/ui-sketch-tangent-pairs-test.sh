#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SymbolHover.cpp app/sketch/SymbolHover.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchOverlay.hpp app/sketch/SketchController.cpp app/sketch/SketchHoverReveal.cpp
# check-all sources: app/sketch/HoverReveal.cpp app/sketch/GlyphRows.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-pairs.mitcad-ui tools/ui-scripts/sketch-tangent-pairs.json
# A Tangent between two curves shows a symbol beside each of them
# (mitcad#5894, GitHub mitcad/Mitcad#1839): a slot's end arc tangent to a
# vertical construction line and to a bottom line showed the second
# Tangent beside the line only, as the arc already showed the first one's.
# The shared input script tools/ui-scripts/sketch-tangent-pairs.mitcad-ui
# (also run by tools/ui-windows-sketch-tangent-pairs-test.ps1) on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-tangent-pairs.json), in
# the Floating and the Docked layout:
#   - in either order of creation the arc shows a symbol of each Tangent
#     and each line its own (four symbols for two ids); each of the arc's
#     symbols selects its own Tangent alone and its hover shows its own
#     pair; Delete from either side removes that Tangent alone, the arc
#     keeping the other's symbol, and Undo brings both symbols back; with
#     the symbols hidden a rest on the arc reveals both Tangents;
#   - a circle with two lines tangent to it shows a symbol of each, also
#     where the line already shows another circle's (inactive) Tangent.
# The Filter, the zoom, a crowded row, active neighbours and reopening are
# the view test's (tools/ui-sketch-tangent-pairs-view-test.sh, mitcad#6164).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-tangent-pairs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run; another
# for the run on a small screen, which may go beside this one
# (tools/ui-sketch-tangent-pairs-small-screen-test.sh), and another for the
# Docked run (mitcad#5991).
work=$root/build/ui-sketch-tangent-pairs${UI_WORK_SUFFIX:-}${UI_PASS_SUFFIX-}
mkdir -p "$work"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
# A rest of 1.5 s and a linger of 5 s: a loaded machine's steps stay in
# time.
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-tangent-pairs.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-tangent-pairs.json" --save "$work/tangent-pairs.mitcad" || exit 1

# kept_after_delete deleted other entity: between the driver's Delete key
# and its Undo key, in each such window that deletes <deleted>, the glyph
# log places <other>'s symbol beside <entity> and no symbol of <deleted>:
# the deleted Tangent took no other one with it. (The repaint after the
# delete is logged before the "Deleted" line, so the window starts at the
# key, not at that line.)
kept_after_delete() {
  awk -v gone="Deleted $1" -v dropped="Constraint $1 glyph at " \
    -v kept="^Constraint $2 glyph at [0-9]+,[0-9]+ [(]tangent by $3[)]\$" '
    /^TestDriver: line [0-9]+: key Delete$/ { open = 1; del = 0; seen = 0; stale = 0; next }
    open && /^TestDriver: line [0-9]+: key ctrl[+]z$/ {
      open = 0
      if (del) { windows++; if (seen && !stale) good++ }
      next
    }
    open && $0 == gone { del = 1 }
    open && index($0, dropped) == 1 { stale = 1 }
    open && $0 ~ kept { seen = 1 }
    END { exit !(windows > 0 && good == windows) }' "$UI_LOG" ||
    ui_fail "after $1 was deleted, $2's symbol beside $3 is not placed"
  echo "ok   after $1 was deleted, $2's symbol stays beside $3"
}

# run_layout name chrome: the input script in that layout.
run_layout() {
  echo "--- $1"
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/tangent-pairs.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch tangent pairs driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Sketch symbol hover: k12 shows c4 c10 in #' "$1: the arc's second Tangent symbol shows its own pair"
  ui_expect_log 'Sketch symbol hover: k11 shows c4 c7 in #' "$1: the arc's first Tangent symbol shows its own pair"
  ui_expect_log 'Sketch hover reveals c4: constraints k11 k12; ' "$1: a rest on the arc reveals both Tangents"
  kept_after_delete k12 k11 c4
  kept_after_delete k25 k26 c18
  ui_expect_log 'TestDriver: done' "$1: four symbols for two Tangents, picked, hovered, deleted and undone"
}

ui_start_display
run_layout 'Floating' floating
if ui_layout_part docked; then
  run_layout 'Docked' docked
fi
ui_finish 'UI sketch tangent pairs'
