#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-drawing/src
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-label-height.mitcad-ui tools/ui-scripts/drawing-label-height.json
# A drawing's View Label Height (mitcad#4360) through the real UI, the
# input script tools/ui-scripts/drawing-label-height.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/drawing-label-height.json: a
# drawing with a front view and a section A-A of it): 3.5 in View Label
# Height (mm) of the sheet's panel makes the section's label 3.5 mm high
# (its box in the log), one Undo puts it back to 5 mm.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-label-height-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-label-height.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-label-height.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-label-height.json" --save "$work/label-height.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/label-height.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing label height driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing view label boxes: ' 'the section label was drawn on the sheet'
ui_expect_log '"label_height":3.5' 'View Label Height (mm) sent the drawing edit'
ui_expect_log 'TestDriver: done' '3.5 made the label 3.5 mm high and Undo put it back to 5 mm'
ui_finish 'UI drawing label height'
