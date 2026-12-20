#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_snap.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/drafting/src/modify.rs core/drafting/src/pedit.rs core/drafting/src/select.rs core/model-api/src/drafting.rs
# check-all sources: tools/ui-scripts/drafting-model-box.mitcad-ui tools/ui-scripts/drafting-model-box.json
# Drawing and dimensioning a box on a drawing's Model tab as a user does
# (mitcad#5346): through the real UI, the shared input script
# tools/ui-scripts/drafting-model-box.mitcad-ui (also run by
# tools/ui-windows-drafting-model-box-test.ps1 and
# tools/ui-macos-drafting-model-box-test.sh) on
# the design that mitcad-cli makes (tools/ui-scripts/drafting-model-box.json:
# a block, no drawing): Create Drawing, its Model tab ending Base View and
# disabling the sheet-only tools, the ribbon's Rectangle and Line and
# Polyline typed drawing three boxes by clicks, the ribbon's Dimension and
# Linear, Aligned, Angular and Ordinate typed dimensioning them by corners
# snapped and sides picked, each tied to its box, and Stretch moving the
# boxes' sides with the dimensions following; a slot drawn by Polyline
# with an arc segment, Radius, Diameter and Arc Length on the arc segment
# clicked, following it stretched (mitcad#5350).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-model-box-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-model-box.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-model-box.json" --save "$work/box.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-model-box.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/box.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting Model tab box driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing tool Rectangle runs rectangle in the model space' "the ribbon's Rectangle ran on the Model tab"
ui_expect_log '"undo":"Rectangle in the model space of ' 'the rectangle drawn by clicks'
ui_expect_log 'Drawing tool Dimension runs dim_linear in the model space' "the ribbon's Dimension ran on the Model tab"
ui_expect_log '"undo":"Stretch in the model space of ' 'the boxes stretched'
ui_expect_log '"undo":"Arc Length in the model space of ' "the polyline's arc segment dimensioned"
ui_expect_log 'TestDriver: done' 'the boxes drawn and dimensioned, the dimensions following them'
ui_finish 'UI drafting Model tab box'
