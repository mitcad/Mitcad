#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/sketch core/solver core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-line-snap-alignment.mitcad-ui tools/ui-scripts/sketch-line-snap-alignment.json
# check-all sources: tools/ui-scripts/sketch-line-snap-alignment-verify.py
# A line ended on a sketch line with a level or plumb direction near
# (mitcad#2771, GitHub mitcad/Mitcad#846), through the real UI on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-line-snap-alignment.json):
# clicked a little off the crossing, the end goes to where the direction
# crosses the line, held on it by a Coincident, and the line keeps its
# Horizontal or Vertical constraint, in one undo step; where the crossing
# lies off the line's segment the end stays where it snapped and no
# direction constraint is tried. The steps are
# tools/ui-scripts/sketch-line-snap-alignment.mitcad-ui; the captured sketch
# is checked by tools/ui-scripts/sketch-line-snap-alignment-verify.py.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-line-snap-alignment-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-line-snap-alignment.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-line-snap-alignment.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-line-snap-alignment.json" --save "$work/aligned.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/aligned.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch line snap alignment driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Constraint added automatically: horizontal' 'a level line ended on a vertical line keeps Horizontal'
ui_expect_log 'Constraint added automatically: vertical' 'a plumb line ended on a horizontal line keeps Vertical'
ui_expect_log 'TestDriver: done' 'ends moved to the crossings, and none off a segment'
python3 -I "$here/ui-scripts/sketch-line-snap-alignment-verify.py" "$work" ||
  ui_fail 'the captured sketch does not show the ends and constraints as expected'
ui_finish 'UI sketch line snap alignment'
