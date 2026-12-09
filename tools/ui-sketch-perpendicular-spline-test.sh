#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchOverlay.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-perpendicular-spline.mitcad-ui tools/ui-scripts/sketch-perpendicular-spline.json
# Perpendicular of a line and a spline (mitcad#3902) through the real UI on
# a design that mitcad-cli makes (tools/ui-scripts/sketch-perpendicular-spline.json):
# Shift+R, the line, then the spline add one perpendicular; the line,
# whose end a Coincident holds on the spline, turns until it is at right
# angles to the spline there, its symbol shows, and one undo step takes it
# away. The steps are tools/ui-scripts/sketch-perpendicular-spline.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-perpendicular-spline-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-perpendicular-spline.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work} MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-perpendicular-spline.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-perpendicular-spline.json" --save "$work/perpendicular-spline.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/perpendicular-spline.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch Perpendicular spline driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added constraint perpendicular k' 'Perpendicular took the line and the spline'
ui_expect_log '(perpendicular by c8)' "the Perpendicular's symbol shows"
ui_expect_log 'TestDriver: done' 'the line turned to the right angle at its contact, one undo step'
ui_finish 'UI sketch Perpendicular of a line and a spline'
