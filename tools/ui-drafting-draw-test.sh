#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_snap.rs core/drafting/src/command core/drafting/src/snap
# check-all sources: tools/ui-scripts/drafting-draw.mitcad-ui tools/ui-scripts/drafting-draw.json
# The 2D drafting draw commands (mitcad#4740) through the real UI, the
# shared input script tools/ui-scripts/drafting-draw.mitcad-ui (also run by
# tools/ui-windows-drafting-draw-test.ps1 and
# tools/ui-macos-drafting-draw-test.sh) on the design that mitcad-cli makes
# (tools/ui-scripts/drafting-draw.json: Drawing1 with one A3 sheet and two
# crossing lines in its paper space): every draw command typed on the
# command line (Polyline with an arc, Polygon, Spline, Donut and the
# others) and a circle's center snapped to the lines' intersection, each
# one undo step, each picked back from the model.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-draw-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-draw.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-draw.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-draw.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting draw driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"undo":"Polyline in the paper space of Sheet1 of Drawing1"' 'Polyline drew one undo step'
ui_expect_log '"undo":"Ellipse in the paper space of Sheet1 of Drawing1"' 'Ellipse drew one undo step'
ui_expect_log 'Drafting snap click: intersection at 70,100' "the circle's center snapped to the intersection"
ui_expect_log 'TestDriver: done' 'the sheet took the drawn entities'
ui_finish 'UI drafting draw'
