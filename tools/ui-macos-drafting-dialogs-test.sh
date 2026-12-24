#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/model-api/src/drafting_qselect_choices.rs core/model-api/src/drafting_select.rs core/model-api/src/drafting_images.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/registry.rs core/drafting/src/underlay.rs
# check-all sources: tools/ui-scripts/drafting-dialogs.mitcad-ui tools/ui-scripts/drafting-dialogs.json tools/ui-scripts/drafting-images-plan.json tools/ui-scripts/drafting-images-site.png
# The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453):
# the shared input script tools/ui-scripts/drafting-dialogs.mitcad-ui of
# tools/ui-drafting-dialogs-test.sh in the Qt frontend: Quick Select from
# the Drafting tab, typed and from the panel; Image Adjust from the drawing
# area's menu, typed and from the Properties section; PDF Adjust's
# Monochrome; both dialogs in the dark theme.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dialogs-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-dialogs.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# The image and the PDF page beside the design.
cp "$here/ui-scripts/drafting-images-site.png" "$MITCAD_TEST_WORK/site.png" || exit 1
"$cli" run "$here/ui-scripts/drafting-images-plan.json" --save "$MITCAD_TEST_WORK/plan.mitcad" || exit 1
"$cli" plot "$MITCAD_TEST_WORK/plan.mitcad" "$MITCAD_TEST_WORK/plan.pdf" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dialogs.mitcad-ui \
  ui_run_app drafting-dialogs --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log 'Quick Select dialog found 2 entities, 2 selected' 'the circles on one layer selected by the dialog'
ui_expect_log 'Drafting dialog from the command line: qselect' 'qselect typed opened the dialog'
ui_expect_log 'Image Adjust closed by Cancel: ' 'Cancel took the preview back'
ui_expect_log 'Image Adjust kept: ' 'OK kept the values'
ui_expect_log 'Drafting dialog from the command line: pdfadjust' 'pdfadjust typed opened the dialog'
ui_expect_log '^TestDriver: done' 'the dialogs selected and adjusted, one undo step each'
ui_expect_no_log 'TestDriver: FAIL' 'no failed dialog assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting Quick Select and Image Adjust dialogs'
