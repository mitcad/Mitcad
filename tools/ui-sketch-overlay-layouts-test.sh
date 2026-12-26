#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/OverlayLayouts.hpp app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchHoverReveal.cpp app/sketch/SymbolFilter.hpp app/view/OcctViewerSketchView.cpp
# check-all sources: app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-overlay-layouts.mitcad-ui tools/ui-scripts/sketch-hover-reveal-held.json
# Pointer moves over an open sketch lay out its dimensions and constraint
# symbols no more (mitcad#6625: a move asked three times what lies under
# it, each laying out every dimension twice and every symbol once, and the
# paint did it again) through the real UI, the input script
# tools/ui-scripts/sketch-overlay-layouts.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-hover-reveal-held.json): moves
# over nothing, a curve, a value and a symbol lay out nothing; a zoom, a
# selection, Show points, a reveal and an edit lay them out again, where a
# new layout puts them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-overlay-layouts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-sketch-overlay-layouts
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
# A rest of 4 s: the moves over the line are no rest on a loaded machine.
export MITCAD_TEST_REVEAL_MS=4000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-overlay-layouts.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-hover-reveal-held.json" --save "$work/layouts.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/layouts.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch overlay layouts driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail 'the driver failed'; exit 1; }
ui_expect_log 'TestDriver: sketch layouts same: 0 layout(s) of the dimensions, 0 of the symbols' 'pointer moves lay out nothing'
ui_expect_log 'TestDriver: done' 'a change of the view, the selection, the points, the reveal and the sketch lays out again'
ui_finish 'UI sketch overlay layouts'
