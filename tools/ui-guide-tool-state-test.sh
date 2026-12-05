#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials/GuideStep.cpp app/tutorials/GuideStep.hpp app/tutorials/TutorialGuide.cpp
# check-all sources: app/tutorials/TutorialGuide.hpp app/tutorials/MainWindowGuide.cpp app/MainWindow.cpp
# check-all sources: app/MainWindowOverCommand.cpp app/MainWindowSheet.cpp app/MainWindowSketch3d.cpp
# check-all sources: app/drawings/MainWindowDrawings.cpp app/drawings/DrawingWorkspace.hpp
# check-all sources: app/sketch/SketchController.cpp app/tutorials/MainWindowTutorials.cpp
# check-all sources: tools/ui-scripts/guide-tool-state.mitcad-ui
# A tutorial's guide steps on the interactive tool on (mitcad#3253, GitHub
# mitcad/Mitcad#940) through the real UI, the input script
# tools/ui-scripts/guide-tool-state.mitcad-ui, in an empty design: the
# guide's state names the tool on by its command id, selection when none
# is; a step waiting for Rectangle to leave with the sketch open is not done
# by Esc taking back a first corner and is done by the Esc that ends the
# tool, and not by Finish Sketch; Circle and Sketch Dimension entered and
# left; Extrude's OK and Cancel and Split for Print Bed's Cancel (the Make
# workspace) told apart; a started step and Fit View's command step as
# before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-guide-tool-state-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/guide-tool-state.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'guide tool state driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -E 'TestDriver|Guide: |Active tool: ' "$UI_LOG" | tail -30 >&2; ui_fail 'guide tool state driver failed'; exit 1; }
ui_expect_log 'Guide: step esc done: tool sketch.rectangle left (ended) in sketch' 'Rectangle left with the sketch open completes its step'
ui_expect_log 'Guide: step circle-off done: tool sketch.circle left (ended) in sketch' 'Circle entered and left'
ui_expect_log 'Guide: step dimension-off done: tool sketch.dimension left (ended) in sketch' 'Sketch Dimension entered and left'
ui_expect_log 'Guide: step finish tool sketch.rectangle left (ended) in idle, not its sketch' 'Finish Sketch does not complete the Rectangle step'
ui_expect_log 'Guide: step extrude-ok done: tool solid.extrude left (commit) in idle' 'Extrude OK completes the commit step, Cancel did not'
ui_expect_log 'Guide: step split-cancel done: tool make.split_for_bed left (cancel) in idle' 'Split for Print Bed Cancel is a cancel'
ui_expect_log 'Guide: step fit done: command view.fit finished' 'Fit View completes its command step as before'
ui_expect_log 'TestDriver: done' 'guide tool state steps completed'
ui_finish 'UI guide steps on the interactive tool'
