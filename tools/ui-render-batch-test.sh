#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render app/MainWindowRender.cpp app/framework/NumberedFileName.cpp
# check-all sources: tools/ui-scripts/render-batch.mitcad-ui tools/ui-scripts/render-batch.json
# Render All Shots of checked standard views (mitcad#5432, GitHub
# mitcad/Mitcad#1728) through the real UI: the script
# tools/ui-scripts/render-batch.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/render-batch.json, no shots), in the Floating layout:
# Front, Right and Top checked in the Output stage's list are rendered
# fitted to the bodies and saved as render-batch-Front.png, -Right.png and
# -Top.png without a question, also while the view is orbited and Design is
# chosen meanwhile (the batch goes on, the status line counts, nothing is
# cancelled); with Home checked too and the 2 x 2 box on, also
# render-batch-4 views.png of twice the width and height; Save… of a render
# of the view proposes render-batch-001.png, then render-batch-002.png.
# Cycles renders on the CPU.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-render-batch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-render-batch.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=80
export MITCAD_TEST_INPUT=$here/ui-scripts/render-batch.mitcad-ui
export MITCAD_RENDER_SAMPLES=16
mkdir -p "$UI_CONFIG/Mitcad"
printf '[render]\ndevice=cpu\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

export MITCAD_TEST_WORK=$work/floating
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/render-batch.json" --save "$MITCAD_TEST_WORK/render-batch.mitcad" ||
  { ui_fail "mitcad-cli"; exit 1; }
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$MITCAD_TEST_WORK/render-batch.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "render batch driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "Render All Shots of the checked views"
ui_expect_log 'Render all shots goes on in the background' "the batch goes on after Design is chosen"
ui_expect_log 'Render all shots done: 3 of 3' "Front, Right and Top rendered"
ui_expect_log 'Render all shots: 2 x 2 image saved as ' "the 2 x 2 image"
for view in Front Right Top Home "4 views" 001 002; do
  [ -s "$MITCAD_TEST_WORK/render-batch-$view.png" ] || ui_fail "no image render-batch-$view.png"
done
echo "ok   the images of the views, the 2 x 2 image and the numbered saves"
ui_finish 'UI Render batch'
