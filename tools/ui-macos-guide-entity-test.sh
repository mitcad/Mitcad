#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials/GuideStep.cpp app/tutorials/TutorialGuide.cpp app/tutorials/MainWindowGuide.cpp
# check-all sources: app/MainWindow.hpp tools/ui-scripts/guide-entity.mitcad-ui
# A tutorial's guide step on an exact entity of the design (mitcad#3254) on
# macOS, as tools/ui-guide-entity-test.sh on Linux: the shared steps
# tools/ui-scripts/guide-entity.mitcad-ui in an empty design in the Qt
# frontend (a kind-only step done by any side of a rectangle; a curve the
# sketch does not have reported missing; the rectangle's right side
# outlined, its other sides mismatches, the outline following a zoom and
# turns, and a click at its middle completing the step).
# Usage: tools/ui-macos-guide-entity-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-guide-entity-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=180
MITCAD_TEST_INPUT=$here/ui-scripts/guide-entity.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app guide-entity --ui=qt --no-recovery --no-mcp
ui_expect_log 'Guide: step any done: a sketch_curve picked' 'a kind-only step is done by any side, as before'
ui_expect_log 'Guide: step gone target missing: sketch curve c999 of ' 'a curve the sketch does not have is reported missing'
ui_expect_log 'Guide: step right pick sketch curve ' 'another side of the same kind is a mismatch'
ui_expect_log 'Guide: step right done: sketch curve ' 'the right side picked at its outline after a zoom and turns completes it'
ui_expect_log '^TestDriver: done' 'guide entity steps completed'
ui_expect_no_log 'TestDriver: FAIL' 'no failed guide entity assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt guide steps on an exact entity'
