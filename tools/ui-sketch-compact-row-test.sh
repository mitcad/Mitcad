#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/GlyphRows.cpp
# check-all sources: app/sketch/GlyphRows.hpp app/sketch/SketchHoverReveal.cpp app/sketch/HoverReveal.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/framework/TestDriverSketch.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-compact-row.mitcad-ui tools/ui-scripts/sketch-compact-row.json
# A crowded row of constraint symbols collapsed into its compact mark
# (mitcad#4575, cloud report #1804) through the real UI, the input script
# tools/ui-scripts/sketch-compact-row.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-compact-row.json): the crowded row is one
# mark while a row with room keeps its symbols; a rest on the mark unfolds
# the row, whose symbols are each seen and picked on their own, and a click
# on one selects that constraint alone; with Show constraints off no mark
# is drawn and a rest on the point still reveals its symbols.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-compact-row-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-compact-row.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
# A rest of 1.5 s and a linger of 5 s: a loaded machine's steps stay in
# time, and the pointer goes from the mark to the symbols within the linger.
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-compact-row.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-compact-row.json" --save "$work/compact.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/compact.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch compact row driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch compact row of p3 unfolded: k9 k10 p3' 'a rest on the compact mark unfolds the row'
ui_expect_log 'symbol(s) and value(s) of p3 seen and picked on their own' 'the unfolded symbols are each seen and picked'
ui_expect_log 'Selected: 1 constraint [constraint k10 of F1]' 'a click on an unfolded symbol selects that constraint alone'
ui_expect_log 'TestDriver: done' 'the compact row unfolded and picked'
ui_finish 'UI sketch compact row'
