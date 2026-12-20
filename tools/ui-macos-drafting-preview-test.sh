#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SnapMarkers.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_preview.rs core/model-api/src/drafting_snap.rs core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/render.rs core/drafting/src/snap
# check-all sources: tools/ui-scripts/drafting-preview.mitcad-ui tools/ui-scripts/drafting-preview.json
# Live previews of the 2D drafting commands (mitcad#5542): the shared
# input script tools/ui-scripts/drafting-preview.mitcad-ui of
# tools/ui-drafting-preview-test.sh in the Qt frontend: the pointer moved
# during Line, Circle, Move and a Linear dimension on the Model tab, each
# preview read from the drawing area's log.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-preview-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-preview.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-preview.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-preview --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting preview: line at 40,10 from 10,40: 1 added, 0 changed, 0 removed' 'Line previewed its segment with the band'
ui_expect_log '^Drafting preview: circle at 40,10 from 25,10: 1 added, 0 changed, 0 removed' 'Circle previewed the circle through the pointer'
ui_expect_log '^Drafting preview: move at 40,40 from 10,10: 0 added, 1 changed, 0 removed' 'Move previewed the line where it goes'
ui_expect_log '^Drafting preview: dim_linear at 10,10: 1 added, 0 changed, 0 removed' 'the Linear dimension previewed through the pointer'
ui_expect_log '^Drafting preview: rectangle at .* from 20,20: 1 added, 0 changed, 0 removed' 'the first Rectangle in a new drawing previewed'
ui_expect_log '^TestDriver: done' 'every preview followed the pointer and nothing of them stayed'
ui_expect_no_log 'TestDriver: FAIL' 'no failed preview assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting preview'
