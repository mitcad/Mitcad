#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/DrawingConstraints.cpp app/sketch/SketchPreferences.hpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-constraints-while-drawing.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-constraints-while-drawing.json
# check-all sources: tools/ui-scripts/sketch-constraints-while-drawing-verify.py
# Add constraints while drawing (mitcad#4341) through the real UI, the input
# script tools/ui-scripts/sketch-constraints-while-drawing.mitcad-ui on a
# design that mitcad-cli makes
# (tools/ui-scripts/sketch-constraints-while-drawing.json): turned off in
# Preferences › Sketch, a line from the origin, a line ending on another
# line's end, a nearly level line and a circle centered on an axis add no
# constraint, the inferred Horizontal and the axis hold are logged as
# skipped, and the new points drag freely; the line ended on another's end
# shares its point. Restore Defaults turns it on again. The captured
# sketches are checked by
# tools/ui-scripts/sketch-constraints-while-drawing-verify.py.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-constraints-while-drawing-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-constraints-while-drawing.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-constraints-while-drawing.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-constraints-while-drawing.json" --save "$work/drawing.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drawing.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Add constraints while drawing driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Preferences: add constraints while drawing off' 'turned off in Preferences'
ui_expect_log 'add constraints while drawing is off' 'the inferred direction and the axis hold skipped'
ui_expect_log 'TestDriver: done' 'nothing added while drawing, every new point free, on again after Restore Defaults'
python3 -I "$here/ui-scripts/sketch-constraints-while-drawing-verify.py" "$work" ||
  ui_fail 'the captured sketch does not show the drawing without constraints'
ui_finish 'UI sketch Add constraints while drawing'
