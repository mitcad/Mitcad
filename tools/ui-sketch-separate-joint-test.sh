#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-separate-joint.mitcad-ui tools/ui-scripts/sketch-separate-joint.json
# A joint separated again (mitcad#5551), the shared input script
# tools/ui-scripts/sketch-separate-joint.mitcad-ui (also run by
# tools/ui-windows-sketch-separate-joint-test.ps1 and
# tools/ui-macos-sketch-separate-joint-test.sh): two lines joined with
# Coincident share one point; deleting the joint's Coincident symbol gives
# the second line an end of its own and it drags away alone; undone, Split
# at Point at the joint does the same; at a free end it is refused. Then a
# reported design's dimensioned corner (mitcad#5778): two lines sharing
# their end with no Coincident, separated by each route; a press within
# the pick distance along either line takes that line's end, one farther
# along it the line, and the ends stay apart after the sketch is opened
# again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-separate-joint-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-separate-joint.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-separate-joint.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-separate-joint.json" --save "$WORK/joint.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/joint.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch separate joint driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Separated joint p4 \(c6 at p[0-9]+\)' 'the joint separated by deleting its Coincident symbol'
ui_expect_log 'Split at Point separated joint p4' 'the joint separated by Split at Point'
ui_expect_log 'Separated joint p4 \(c10 at p[0-9]+\)' 'the dimensioned corner separated by deleting its Coincident symbol'
ui_expect_log 'Split at Point separated joint p4 at \([^)]*\): c10 at' 'the dimensioned corner separated by Split at Point'
ui_expect_log 'TestDriver: done' 'a joint separated by Delete and by Split at Point, one line dragged away alone'
ui_finish 'UI sketch separate a joint'
