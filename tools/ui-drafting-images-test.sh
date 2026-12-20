#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_images.rs core/drafting/src/underlay.rs core/drafting/src/underlay core/drafting/src/render/underlay.rs core/drafting/src/command/image_cmds.rs core/model-drawing/src/plot_image.rs
# check-all sources: tools/ui-scripts/drafting-images.mitcad-ui tools/ui-scripts/drafting-images.json tools/ui-scripts/drafting-images-plan.json tools/ui-scripts/drafting-images-site.png
# 2D drafting images and PDF underlays (mitcad#5219) through the real UI,
# the shared input script tools/ui-scripts/drafting-images.mitcad-ui (also
# run by tools/ui-windows-drafting-images-test.ps1 and
# tools/ui-macos-drafting-images-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-images.json: Drawing1 with a model space
# viewport), saved beside site.png and plan.pdf (an A4 sheet of
# tools/ui-scripts/drafting-images-plan.json plotted by mitcad-cli): the
# image and the page attached, clipped and faded at the command line, the
# sheet's viewport showing them and the sheet plotted.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-images-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-images.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-images.json" --save "$work/drafting.mitcad" || exit 1
# The image and the PDF page beside the design.
cp "$here/ui-scripts/drafting-images-site.png" "$work/site.png" || exit 1
"$cli" run "$here/ui-scripts/drafting-images-plan.json" --save "$work/plan.mitcad" || exit 1
"$cli" plot "$work/plan.mitcad" "$work/plan.pdf" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-images.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting images driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"undo":"Attach Image in the model space of Drawing1"' 'the image was attached'
ui_expect_log '"undo":"Image Clip in the model space of Drawing1"' 'the image was clipped'
ui_expect_log '"undo":"Attach PDF in the model space of Drawing1"' 'the PDF page was attached'
ui_expect_log '"undo":"PDF Clip in the model space of Drawing1"' 'the PDF page was clipped'
ui_expect_log '"undo":"Image Adjust in the model space of Drawing1"' 'the image was faded'
ui_expect_log 'TestDriver: done' 'the drawing drew and plotted its image and PDF page'
# The plotted PDF holds the image as an image object (mitcad#5318).
grep -aqE '/Subtype[[:space:]]*/Image' "$work/images-plot.pdf" ||
  ui_fail 'the plotted PDF holds no image'
ui_finish 'UI drafting images'
