#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPickList.cpp app/sketch/SketchPickListView.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchSnap.cpp app/sketch/DrawTools.cpp app/sketch/SketchItemList.cpp
# check-all sources: core/sketch/src/modify.rs core/sketch/src/convert.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-projected-point-delete.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-projected-point-delete.json
# Deleting a projected point a line was drawn from (mitcad#3182, GitHub
# mitcad/Mitcad#1103) through the real UI, the input script
# tools/ui-scripts/sketch-projected-point-delete.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-projected-point-delete.json): a
# line drawn from a projected point gets a start of its own held on it; a
# press held still there lists both points in words and either row selects
# its point alone; Delete on the projected point keeps the line.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-projected-point-delete-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-projected-point-delete.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$work/workflow.mitcad-ui
export MITCAD_TEST_WORK=$work
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch2 at '/" \
  "$here/ui-scripts/sketch-projected-point-delete.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$cli" run "$here/ui-scripts/sketch-projected-point-delete.json" --save "$work/projected-point.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/projected-point.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "projected point driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' \
  "line from a projected point kept on Delete; coincident points listed and each picked alone"
ui_finish 'UI sketch projected point delete'
