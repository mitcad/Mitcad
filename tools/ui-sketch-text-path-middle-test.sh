#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchModel.cpp app/commands/SketchCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-text-path-middle.mitcad-ui tools/ui-scripts/sketch-text-path-middle.json
# check-all sources: tools/ui-scripts/sketch-text-path-middle-check.json
# A sketch text centered on a path (mitcad#5231), the shared input script
# tools/ui-scripts/sketch-text-path-middle.mitcad-ui (also run by
# app.ui-windows-sketch-text-path-middle and
# app.ui-macos-sketch-text-path-middle): a line picked in Edit Text's
# Path, Vertical Alignment Middle, OK; Edit Text opened again shows
# Middle. The saved text has the path's valign middle, lies where a text
# without a path anchored at the line's start with Vertical Alignment
# Middle lies, and moves with the line
# (tools/ui-scripts/sketch-text-path-middle-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-text-path-middle-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-text-path-middle.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-text-path-middle.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-text-path-middle.json" --save "$WORK/text.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/text.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch text path middle driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Edit Text centered the text on its path and showed Middle again'
"$CLI" run "$here/ui-scripts/sketch-text-path-middle-check.json" --open "$WORK/text.mitcad" ||
  ui_fail 'the saved text is not centered on its path'
ui_finish 'UI sketch text centered on its path'
