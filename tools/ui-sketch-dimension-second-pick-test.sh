#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchTool.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchOverlay.hpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver tools/cli core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-dimension-second-pick.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-dimension-second-pick.json
# Sketch Dimension's place step keeps a second pick in sight (mitcad#4792,
# GitHub #1644), through the real UI on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-dimension-second-pick.json: a profile 30 mm
# tall rounded by an arc, a line across it): with the line picked, the arc
# under the pointer is the hover, the preview's value moves off it
# (mitcad#4689) and its highlight is drawn over the preview, and a click
# takes it as the second pick (a point_line_distance from its centre to the
# line); placed in empty space, 14 typed adds the dimension and its value
# lands where the preview showed it. The steps are
# tools/ui-scripts/sketch-dimension-second-pick.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-dimension-second-pick-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-dimension-second-pick.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-dimension-second-pick.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-dimension-second-pick.json" --save "$work/profile.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/profile.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'dimension second pick driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch Dimension prompt: click where the value goes' 'the line picked: the place step'
grep -Eq 'Sketch overlay hover over the preview: c[0-9]+$' "$UI_LOG" ||
  { ui_fail 'the arc under the pointer was not highlighted over the preview'; exit 1; }
echo 'ok   the arc under the pointer highlighted over the preview'
grep -Eq 'Sketch Dimension preview moved off the pointer: c[0-9]+ ' "$UI_LOG" ||
  { ui_fail 'the value did not move off the arc under the pointer'; exit 1; }
echo 'ok   the value moved off the arc under the pointer'
grep -Eq 'Sketch Dimension second pick c[0-9]+: point_line_distance$' "$UI_LOG" ||
  { ui_fail 'a click on the highlighted arc was not taken as the second pick'; exit 1; }
echo 'ok   a click on the arc taken as the second pick: a line-to-arc dimension'
grep -Eq 'Added dimension k[0-9]+ point_line_distance d[0-9]+ = 14 mm$' "$UI_LOG" ||
  { ui_fail 'no point_line_distance added with the value 14'; exit 1; }
echo 'ok   the dimension between the line and the arc added with the value 14'
grep -Eq 'Sketch Dimension placed k[0-9]+ \(point_line_distance\): its value where the preview showed it' "$UI_LOG" ||
  { ui_fail 'the value did not land where the preview showed it'; exit 1; }
echo 'ok   the value landed where the preview showed it'
ui_expect_log 'TestDriver: done' 'the dimension preview keeps a second pick in sight'
ui_finish 'UI sketch dimension second pick in sight'
