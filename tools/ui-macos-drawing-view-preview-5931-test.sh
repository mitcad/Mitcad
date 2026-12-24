#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/framework/TestDriverSketch.cpp core/model-api/src/drawings.rs
# check-all sources: core/model-api/src/drawing_view_preview.rs
# check-all sources: tools/ui-scripts/drawing-view-preview-5931.mitcad-ui tools/ui-scripts/drawing-view-preview-5931.json
# Previews of views being placed (mitcad#5931): the shared input script
# tools/ui-scripts/drawing-view-preview-5931.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-view-preview-5931.json: a block
# and its front view at 1:1): Base View at 1:2 shown where the click puts it
# at its scale and placed there from the projection cache in one undo step,
# the projected view beside it worked out in a job and kept in line, a
# detail at 5:1 shown where it goes and Esc placing nothing. The shared
# steps of tools/ui-drawing-view-preview-5931-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-view-preview-5931-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=420
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-view-preview-5931.json" --save "$MITCAD_TEST_WORK/block.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drawing-view-preview-5931.mitcad-ui \
  ui_run_app drawing-view-preview-5931 --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/block.mitcad"
# Its place follows the pointer, which lands on a pixel: the input script
# checks it to the millimetre; here its size and scale.
ui_expect_log 'Drawing view preview: base at [0-9.]+,[0-9.]+, 20[.]0 x 10[.]0 mm, scale 0[.]5, ' 'Base View at 1:2 shown at the pointer at its size'
ui_expect_log 'Drawing view preview: detail at [0-9.]+,[0-9.]+, [0-9.]+ x [0-9.]+ mm, scale 5, ' 'the detail at 5:1 shown where it goes'
ui_expect_log '^TestDriver: done' 'the views shown where they go at their scale, placed from the cache, Esc places nothing'
ui_expect_no_log 'TestDriver: FAIL' 'no failed view preview assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drawing: previews of views being placed'
