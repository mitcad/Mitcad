#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/drawings/DrawingSketchEditor.cpp app/drawings/MainWindowDrawingSketch.cpp
# check-all sources: app/sketch/SketchController.cpp app/browser/DocumentSnapshot.cpp app/framework/DocumentSession.cpp
# check-all sources: tools/ui-scripts/drawing-sketch-drag-reads.mitcad-ui tools/ui-scripts/drawing-sketch-drag-reads.json
# A held drag in a drawing's sketch keeps the last snapshot of the design and
# reads no profiles until the release (mitcad#6875), as a design sketch's
# does (ui-sketch-drag-regions), through the real UI: the input script
# tools/ui-scripts/drawing-sketch-drag-reads.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-sketch-drag-reads.json: a plate,
# its top view at 2:1 with Sketch1, one free line). The line's point is
# dragged on the sheet with the button held; another command that comes
# meanwhile has everything read, whether the sketch stays open (its own, a
# new name) or is finished by it (a new drawing, mitcad#6820); after the
# release the sheet shows the line where it was dropped.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-drag-reads-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
export MITCAD_LOG_TIMING=1
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sketch-drag-reads.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-drag-reads.json" --save "$work/drag.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-drag-reads.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drag.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch drag driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'held drag: the last one kept' 'the held steps kept the last snapshot and read no profiles'
ui_expect_log 'TestDriver model command: edit_drawing_sketch' 'another command of the sketch while the button was held read everything'
ui_expect_log 'Dragged p' 'the point dropped'
ui_expect_log 'Drawing sketch left for add_drawing' 'a command that finished the sketch while the button was held read everything'
ui_expect_log 'TestDriver: done' 'the sheet shows the line where it was dropped'
ui_finish 'UI drawing sketch drag without reading the design'
