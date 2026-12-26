#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchController.cpp app/MainWindow.cpp app/MainWindowJobs.cpp
# check-all sources: core/model-api/src/drawing_sketches.rs core/model-api/src/drawings.rs tools/cli
# check-all sources: tools/ui-scripts/drawing-sketch-other-edits.mitcad-ui tools/ui-scripts/drawing-sketch-other-tools.json
# The drawing's other edits made while a drawing sketch is open in the
# Design sketch editor (mitcad#6820) through the real UI, the input script
# tools/ui-scripts/drawing-sketch-other-edits.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-sketch-other-tools.json: a
# plate with a hole, its top view at 2:1 with the empty Sketch1): Add
# Revision… and Rotate 90° Left from the view's menu each finish the open
# sketch and are undo steps of their own, which a later Cancel Sketch
# leaves; an edit redone in the open sketch stays too.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-other-edits-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own settings folder, which ui_cleanup takes away.
work=$UI_CONFIG/drawing-sketch-other-edits
mkdir -p "$work"
"$cli" run "$here/ui-scripts/drawing-sketch-other-tools.json" --save "$work/other-edits.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-other-edits.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/other-edits.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch other edits driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sketch left for add_drawing_revision: Sketch1' 'the sketch finished by Add Revision'
ui_expect_log 'Drawing sketch left for edit_drawing_view: Sketch1' 'the sketch finished by the view turned'
ui_expect_log 'Drawing sketch cancelled: Sketch1' 'Cancel Sketch'
ui_expect_log 'TestDriver: done' 'the revision and the turn stayed'
ui_finish 'UI drawing sketch other edits'
