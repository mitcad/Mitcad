#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/Command.hpp app/framework/CommandPanel.cpp app/MainWindowSelection.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-pattern-guide.mitcad-ui tools/ui-scripts/sketch-pattern-guide.json
# The sketch Rectangular Pattern's Guide Curve and Size Increment
# (mitcad#3525, GitHub mitcad/Mitcad#1170) in the Qt frontend on macOS, in
# the Floating and the Docked layout: the shared steps
# tools/ui-scripts/sketch-pattern-guide.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/sketch-pattern-guide.json): a slot's copies whose
# lower cap centers follow an arc while their tops stay level, and a
# circle's copies stepped by a Size Increment, both kept by Edit Pattern.
# As tools/ui-sketch-pattern-guide-test.sh (Linux) and
# tools/ui-windows-sketch-pattern-guide-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-pattern-guide-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-pattern-guide}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-pattern-guide.json" --save "$MITCAD_TEST_WORK/guide.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-pattern-guide.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
UI_TIMEOUT=300
for chrome in floating docked; do
  cp "$MITCAD_TEST_WORK/guide.mitcad" "$MITCAD_TEST_WORK/guide-$chrome.mitcad"
  MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
    ui_run_app "sketch-pattern-guide-$chrome" --ui=qt --no-recovery --no-mcp "--chrome=$chrome" \
    --open "$MITCAD_TEST_WORK/guide-$chrome.mitcad"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the slots follow the arc and the circles step by the Size Increment, both kept by Edit Pattern"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch Rectangular Pattern's Guide Curve and Size Increment; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch Rectangular Pattern's Guide Curve and Size Increment; evidence in $UI_OUT"
