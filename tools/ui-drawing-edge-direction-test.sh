#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_spacing.rs
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-edge-direction.mitcad-ui tools/ui-scripts/drawing-edge-direction.json
# A linear dimension Parallel to Edge or Perpendicular to Edge (mitcad#5429)
# through the real UI, the input script
# tools/ui-scripts/drawing-edge-direction.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-edge-direction.json: a block
# with 45 degree chamfers on its top edges in a front view): the Dimension
# tool's Type Parallel to Edge takes two corners, asks for the edge that
# sets the direction, refuses a click on no straight edge, takes a chamfer
# as the third click and places the projected distance; the panel's
# Direction switches it to Perpendicular to Edge and to Horizontal.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-edge-direction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-edge-direction.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-edge-direction.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-edge-direction.json" --save "$work/chamfered.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/chamfered.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'edge direction driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing hint: Click the edge that sets the direction' 'the third click asked for'
ui_expect_log 'Drawing pick: no straight edge for the direction' 'a click on no straight edge refused'
ui_expect_log '"along":"parallel_to_edge"' 'placed parallel to the chamfer'
ui_expect_log '"along":"perpendicular_to_edge"' 'Direction switched to Perpendicular to Edge'
ui_expect_log 'TestDriver: done' 'the dimension placed by its third click and its Direction switched'
ui_finish 'UI drawing edge direction'
