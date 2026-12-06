#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PatternCommands.cpp app/commands/PatternPlaces.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/features/pattern.rs core/model/src/features/intersection_curve.rs tools/cli
# check-all sources: tools/ui-scripts/path-pattern-run.mitcad-ui tools/ui-scripts/path-pattern-edges.json
# Pattern on Path's run markers in the preview (mitcad#3477, after
# mitcad#3419, GitHub mitcad/Mitcad#1156) through the real UI:
# tools/ui-scripts/path-pattern-run.mitcad-ui on the block that mitcad-cli
# makes (tools/ui-scripts/path-pattern-edges.json): the cube patterned along
# the block's top edge with its tangent chain shows the Start Point marker
# with its arrow the way the copies go, End of run and First bend, each in
# its place: with Start Point 0 the run ends short of the rounded corner;
# Start Point 0.5 moves the start to the middle of the rounded side, and
# Flip turns the arrow and the run the other way.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-path-pattern-run-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-path-pattern-run.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
design=$work/path-pattern-run.mitcad
"$cli" run "$here/ui-scripts/path-pattern-edges.json" --save "$design" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/path-pattern-run.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed or the application ended'; exit 1; }
UI_RUNNER=""
ui_expect_log 'Preview marker direction Pattern on Path Start Point: 1.000,0.000,0.000' \
  'Start Point 0: the arrow along the path from its start'
ui_expect_log 'Preview marker Pattern on Path End of run world ' 'the run'"'"'s end marked'
ui_expect_log 'Preview marker Pattern on Path First bend world ' 'the path'"'"'s first bend marked'
ui_expect_log 'Preview marker direction Pattern on Path Start Point: 0.000,1.000,0.000' \
  'Start Point 0.5: the arrow up the rounded side'
ui_expect_log 'Preview marker direction Pattern on Path Start Point: 0.000,-1.000,0.000' \
  'Flip turned the arrow'
ui_expect_log 'Added Pattern on Path' 'the pattern made'
ui_expect_log 'TestDriver: done' 'Pattern on Path run markers'
ui_finish 'UI Pattern on Path run markers'
