#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/model-api/src/sketch.rs
# A Center Point Arc's typed Radius and Angle become its dimensions
# (mitcad#3320), through the real UI: the shared input script
# tools/ui-scripts/sketch-arc-dimensions.mitcad-ui (also run by
# tools/ui-macos-sketch-arc-dimensions-test.sh) on two empty sketches that
# mitcad-cli makes; mitcad-cli then checks the saved design
# (tools/ui-scripts/sketch-arc-dimensions-check.json): the radius and the
# angle between construction lines from the centre, editable; an angle of
# 180 degrees or more is not a dimension.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-arc-dimensions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-arc-dimensions.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed -e "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  -e "s/^ENTER_SKETCH2$/dblclick-logged '^Timeline Sketch2 at '/" \
  "$here/ui-scripts/sketch-arc-dimensions.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-arc-dimensions.json" --save "$WORK/arcs.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/arcs.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'arc dimensions driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the arc's typed radius and angle are its dimensions, in one undo step"
"$CLI" run "$here/ui-scripts/sketch-arc-dimensions-check.json" --open "$WORK/arcs.mitcad" || exit 1
ui_finish 'UI Center Point Arc typed dimensions'
