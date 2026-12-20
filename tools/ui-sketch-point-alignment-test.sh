#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/solver core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-point-alignment.mitcad-ui tools/ui-scripts/sketch-point-alignment.json
# Resting the pointer on a sketch point acquires it while the Sketch
# Palette's Snap to point alignment is on, and a drawing tool snaps level
# or plumb with it and to where two acquired points' guides cross
# (mitcad#4282, GitHub mitcad/Mitcad#1438), through the real UI on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-point-alignment.json): a
# circle's centre placed plumb with a line's end gets Vertical with it in
# the circle's undo step; a rectangle's corner where two points' guides
# cross gets Horizontal and Vertical; with the setting off nothing is
# acquired or added. The midpoint of a line is acquired as a point
# (mitcad#5755, GitHub mitcad/Mitcad#1808): a corner plumb with it and level
# with a point gets both constraints and follows the midpoint when the line
# moves; a point placed off the guides releases them too, Preferences ›
# Sketch › Snap to alignment guides off shows them without snapping, and
# Add constraints while drawing off snaps without a constraint. The steps are
# tools/ui-scripts/sketch-point-alignment.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-point-alignment-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-point-alignment.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-point-alignment.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-point-alignment.json" --save "$work/points.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/points.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch point alignment driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ' p3 (alignment)' 'a circle centre plumb with a line end gets Vertical'
ui_expect_log ' p4 (alignment)' 'a rectangle corner level with a point gets Horizontal'
ui_expect_log ' c1:mid (alignment)' 'a rectangle corner plumb with a line midpoint gets Vertical'
ui_expect_log 'Alignment guides shown without snapping: plumb with c1:mid' 'guides shown without snapping'
ui_expect_log 'TestDriver: done' 'points acquired, aligned to and turned off'
ui_finish 'UI sketch point alignment'
