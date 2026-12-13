#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_spacing.rs
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-angle-sector.mitcad-ui tools/ui-scripts/drawing-angle-sector.json
# An angle dimension's sector (mitcad#4500) through the real UI, the input
# script tools/ui-scripts/drawing-angle-sector.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-angle-sector.json: a block
# with 45 degree chamfers on its top edges in a front view, an Edge
# Extension of its top edge): the Angle's preview follows the pointer into
# the sector it is in (135 degrees inside the part, 45 outside from the top
# line's extension), the click places that one; Flip to Supplementary
# Angle in its context menu turns it to 135 and back, Ctrl+Z undoes one
# flip; an Edge Extension's line and a Line drawn in the view are picked
# as an angle's lines.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-angle-sector-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-angle-sector.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-angle-sector.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-angle-sector.json" --save "$work/chamfered.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/chamfered.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'angle sector driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing preview: angle a-' 'the preview in the outer sector'
ui_expect_log '"supplementary":true' 'Flip to Supplementary Angle'
ui_expect_log '"kind":"extension_line"' 'an Edge Extension line picked'
ui_expect_log '"kind":"view_line"' 'a line drawn in the view picked'
ui_expect_log 'TestDriver: done' 'the angle placed by its sector, flipped, undone and measured from drawn lines'
ui_finish 'UI drawing angle sector'
