#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/PickList.cpp app/view/PickList.hpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-hold-pick.mitcad-ui tools/ui-scripts/drawing-hold-pick.json
# A drawing dimension picks only what the view draws, and a press held still
# lists the rest (mitcad#3175, GitHub mitcad/Mitcad#1098), through the real
# UI, the shared input script tools/ui-scripts/drawing-hold-pick.mitcad-ui on
# a design that mitcad-cli makes (tools/ui-scripts/drawing-hold-pick.json: a
# board with a plain hole through it 25.4 mm from its long edge, seen end on
# in a top view at 1:2): held on the hole's rim, the list names the hole's
# centre and rim point in words, and the rim point chosen is dimensioned to
# (22.609, on the line from the first pick); a plain click beside the hole's centre takes the centre (or the
# circle), never a rim point beside it: 25.4 from the long edge.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-hold-pick-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-hold-pick.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-hold-pick.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-hold-pick.json" --save "$work/board.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/board.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing hold pick driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing pick list at ' 'the held press listed what lies there'
ui_expect_log 'Drawing annotations drawn: 1 = 22.609' 'the rim point chosen from the list dimensioned'
ui_expect_log 'TestDriver: done' 'a click beside the centre took the centre: 25.4'
ui_finish 'UI drawing hold pick'
