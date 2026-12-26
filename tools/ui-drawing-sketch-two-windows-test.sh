#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchController.cpp app/MainWindow.cpp app/MainWindowJobs.cpp
# check-all sources: app/WindowManager.cpp app/DocumentFrame.cpp
# check-all sources: core/model-api/src/drawing_sketches.rs core/model-api/src/drawings.rs tools/cli
# check-all sources: tools/ui-scripts/drawing-sketch-two-windows.mitcad-ui tools/ui-scripts/drawing-sketch-two-windows.json
# check-all sources: tools/ui-scripts/drawing-sketch-other-tools.json
# A drawing sketch open in one design's window while another sheet is chosen
# in another design's drawing (mitcad#6820) through the real UI, the input
# script tools/ui-scripts/drawing-sketch-two-windows.mitcad-ui on the two
# designs that mitcad-cli makes (drawing-sketch-other-tools.json and
# drawing-sketch-two-windows.json in tools/ui-scripts): the second window's
# undo steps stay as they were, and the first window's sketch stays open
# and is cancelled there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-two-windows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own settings folder, which ui_cleanup takes away.
work=$UI_CONFIG/drawing-sketch-two-windows
mkdir -p "$work"
"$cli" run "$here/ui-scripts/drawing-sketch-other-tools.json" --save "$work/first.mitcad" || exit 1
"$cli" run "$here/ui-scripts/drawing-sketch-two-windows.json" --save "$work/second.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-two-windows.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$work/first.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch two windows driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sheet 2 shown' 'another sheet chosen in the second window'
ui_expect_log 'Drawing sketch cancelled: Sketch1' 'the sketch of the first window still open there'
ui_expect_log 'TestDriver: done' 'each window has its own open sketch'
ui_finish 'UI drawing sketch two windows'
