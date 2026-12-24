#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/model-api/src/drafting_qselect_choices.rs core/model-api/src/drafting_select.rs core/model-api/src/drafting_images.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/registry.rs core/drafting/src/underlay.rs
# check-all sources: tools/ui-scripts/drafting-dialogs.mitcad-ui tools/ui-scripts/drafting-dialogs.json tools/ui-scripts/drafting-images-plan.json tools/ui-scripts/drafting-images-site.png
# The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453)
# through the real UI, the shared input script
# tools/ui-scripts/drafting-dialogs.mitcad-ui (also run by
# tools/ui-windows-drafting-dialogs-test.ps1 and
# tools/ui-macos-drafting-dialogs-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-dialogs.json), saved beside site.png and
# plan.pdf (tools/ui-scripts/drafting-images-plan.json plotted by
# mitcad-cli): Quick Select from the Drafting tab, typed and from the
# panel; Image Adjust from the drawing area's menu (its preview, Cancel),
# typed and from the Properties section (one undo step each); PDF Adjust's
# Monochrome; both dialogs in the dark theme.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-dialogs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-dialogs.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-dialogs.json" --save "$work/drafting.mitcad" || exit 1
# The image and the PDF page beside the design.
cp "$here/ui-scripts/drafting-images-site.png" "$work/site.png" || exit 1
"$cli" run "$here/ui-scripts/drafting-images-plan.json" --save "$work/plan.mitcad" || exit 1
"$cli" plot "$work/plan.mitcad" "$work/plan.pdf" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dialogs.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting dialogs driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Quick Select dialog found 2 entities, 2 selected' 'the circles on one layer selected by the dialog'
ui_expect_log 'Drafting dialog from the command line: qselect' 'qselect typed opened the dialog'
ui_expect_log 'Image Adjust closed by Cancel: ' 'Cancel took the preview back'
ui_expect_log 'Image Adjust kept: ' 'OK kept the values'
ui_expect_log 'Drafting dialog from the command line: pdfadjust' 'pdfadjust typed opened the dialog'
ui_expect_log 'TestDriver: done' 'the dialogs selected and adjusted, one undo step each'
ui_finish 'UI drafting Quick Select and Image Adjust dialogs'
