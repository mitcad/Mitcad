#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials/GuideStep.cpp app/tutorials/GuideStep.hpp app/tutorials/TutorialGuide.cpp
# check-all sources: app/tutorials/TutorialGuide.hpp app/tutorials/MainWindowGuide.cpp app/MainWindow.hpp
# check-all sources: app/framework/Selection.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/guide-entity.mitcad-ui
# A tutorial's guide step on an exact entity of the design (mitcad#3254,
# GitHub mitcad/Mitcad#941) through the real UI, the shared input script
# tools/ui-scripts/guide-entity.mitcad-ui (also run by
# tools/ui-windows-guide-entity-test.ps1 and tools/ui-macos-guide-entity-test.sh)
# in an empty design: a kind-only step done by any side of a rectangle as
# before; a step on a curve the sketch does not have reports it missing and
# stays; a step on the rectangle's right side outlines it, holds the step
# through picks of its top and left sides (mismatches), follows the side
# through a zoom and two turns of the view, and is done by a click at the
# outline's middle.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-guide-entity-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/guide-entity.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'guide entity driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -E 'TestDriver|Guide: ' "$UI_LOG" | tail -20 >&2; ui_fail 'guide entity driver failed'; exit 1; }
ui_expect_log 'Guide: step any done: a sketch_curve picked' 'a kind-only step is done by any side, as before'
ui_expect_log 'Guide: step gone target missing: sketch curve c999 of ' 'a curve the sketch does not have is reported missing'
ui_expect_log 'Guide: step right pick sketch curve ' 'another side of the same kind is a mismatch'
ui_expect_log 'Guide: step right done: sketch curve ' 'the right side picked at its outline after a zoom and turns completes it'
ui_expect_log 'TestDriver: done' 'guide entity steps completed'
ui_finish 'UI guide steps on an exact entity'
