#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_images.rs core/drafting/src/underlay.rs core/drafting/src/underlay core/drafting/src/render/underlay.rs core/drafting/src/command/image_cmds.rs core/model-drawing/src/plot_image.rs
# check-all sources: tools/ui-scripts/drafting-images.mitcad-ui tools/ui-scripts/drafting-images.json tools/ui-scripts/drafting-images-plan.json tools/ui-scripts/drafting-images-site.png
# 2D drafting images and PDF underlays (mitcad#5219): the shared input
# script tools/ui-scripts/drafting-images.mitcad-ui of
# tools/ui-drafting-images-test.sh in the Qt frontend: an image and a PDF
# page attached, clipped and faded, shown through the sheet's viewport and
# plotted.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-images-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-images.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# The image and the PDF page beside the design.
cp "$here/ui-scripts/drafting-images-site.png" "$MITCAD_TEST_WORK/site.png" || exit 1
"$cli" run "$here/ui-scripts/drafting-images-plan.json" --save "$MITCAD_TEST_WORK/plan.mitcad" || exit 1
"$cli" plot "$MITCAD_TEST_WORK/plan.mitcad" "$MITCAD_TEST_WORK/plan.pdf" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-images.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-images --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Attach Image in the model space of Drawing1"' 'the image was attached'
ui_expect_log '"undo":"Image Clip in the model space of Drawing1"' 'the image was clipped'
ui_expect_log '"undo":"Attach PDF in the model space of Drawing1"' 'the PDF page was attached'
ui_expect_log '"undo":"PDF Clip in the model space of Drawing1"' 'the PDF page was clipped'
ui_expect_log '"undo":"Image Adjust in the model space of Drawing1"' 'the image was faded'
ui_expect_log '^TestDriver: done' 'the drawing drew and plotted its image and PDF page'
ui_expect_no_log 'TestDriver: FAIL' 'no failed image assertion'
# The plotted PDF holds the image as an image object (mitcad#5318).
grep -aqE '/Subtype[[:space:]]*/Image' "$MITCAD_TEST_WORK/images-plot.pdf" ||
  ui_fail 'the plotted PDF holds no image'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting images'
