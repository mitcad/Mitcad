#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/browser/DocumentHost.hpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_annotations.rs core/model-drawing/src core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-selection-rows.mitcad-ui tools/ui-scripts/drawing-selection-rows.json
# The shared rows of several selected drawing items (mitcad#5471, GitHub
# mitcad/Mitcad#1749) through the real UI, the input script
# tools/ui-scripts/drawing-selection-rows.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-selection-rows.json: a drawing
# of two base views, three dimensions and a text), in the Floating layout
# (Docked in the twin of this test). Two views selected share Scale, Rotation
# and the on/off rows (Hidden Edges partly checked where they differ), and
# a value set sets both in one undo step, the right-click menu too; three
# dimensions selected by a box share Prefix (blank where they differ, and
# left blank it changes nothing), Inspection outline (mitcad#7749: partly
# checked, the opened design's third dimension having one; set on all
# three, undone and redone), Decimals, Text Before, Arrows and Text
# Height, each set on all three in one step; a text and a dimension share
# Text Height and Color only; one dimension's own Inspection outline is
# turned on, undone and redone in its panel.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-selection-rows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-selection-rows.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-selection-rows.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-selection-rows.json" --save "$work/rows.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/rows.mitcad" "$work/rows-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/rows-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "selection rows driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing panel selection rows: Scale 1:1 | Rotation 0 | Hidden Edges mixed' "$layout: two views shared their rows, Hidden Edges partly checked"
  ui_expect_log 'Drawing panel selection rows: Scale 1:2' "$layout: Scale set both views"
  ui_expect_log 'Drawing box selection: crossing, 3 items' "$layout: a box selected the three dimensions"
  ui_expect_log 'Drawing panel selection rows: Prefix mixed' "$layout: differing prefixes showed blank"
  ui_expect_log 'Drawing panel selection rows: Prefix 2X | Tolerance none | Inspection outline mixed | Decimals 1 | Text Before 3X | Text After none | Arrows outside | Text Height 5' "$layout: each row set all three dimensions"
  ui_expect_log 'Drawing panel selection rows: Text Height 4' "$layout: Text Height set a text and a dimension"
  ui_expect_log 'Drawing panel selection rows: Prefix mixed | Tolerance none | Inspection outline on' "$layout: Inspection outline set all three dimensions"
  ui_expect_log 'Drawing panel Inspection outline: on' "$layout: one dimension's own Inspection outline"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# One layout in each run: Docked (ui_start_app's default there) in the Docked
# twin, Floating in the test's own run. Neither pass uses anything of the
# other's, so the twin does not repeat the Floating one (mitcad#7775).
if ui_layout_part docked; then
  run_layout docked
fi
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI drawing selection rows'
