#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/model-api/src/sketch.rs
# A typed Angle of a Line chain's first line stays its angle dimension from
# the sketch's x axis (mitcad#3598), through the real UI: the shared input
# script tools/ui-scripts/sketch-line-axis-angle.mitcad-ui (also run by
# tools/ui-macos-sketch-line-axis-angle-test.sh) on an empty sketch that
# mitcad-cli makes; mitcad-cli then checks the saved design
# (tools/ui-scripts/sketch-line-axis-angle-check.json): the dimensions in
# each quadrant as reopened, the expressions kept, the lines driven by them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-line-axis-angle-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-line-axis-angle.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed -e "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-line-axis-angle.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-line-axis-angle.json" --save "$WORK/lines.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/lines.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'line axis angle driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the first line's typed angle is its dimension from the x axis, in one undo step"
"$CLI" run "$here/ui-scripts/sketch-line-axis-angle-check.json" --open "$WORK/lines.mitcad" || exit 1
ui_finish 'UI Line typed angle of the first line'
