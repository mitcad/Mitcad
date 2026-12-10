#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/commands/PatternOptions.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-pattern-extent.mitcad-ui tools/ui-scripts/sketch-pattern-guide.json
# The sketch Rectangular Pattern's Distance Type (mitcad#3957, GitHub
# mitcad/Mitcad#1360) in the Qt frontend on macOS, in the Floating and the
# Docked layout: the shared steps tools/ui-scripts/sketch-pattern-extent.mitcad-ui
# on the design mitcad-cli makes (tools/ui-scripts/sketch-pattern-guide.json):
# a circle's copies spread over an Extent, then as many as Fit to Extent
# holds with a Minimum Gap, kept by Edit Pattern. As
# tools/ui-sketch-pattern-extent-test.sh (Linux) and
# tools/ui-windows-sketch-pattern-extent-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-pattern-extent-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-pattern-extent}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-pattern-guide.json" --save "$MITCAD_TEST_WORK/extent.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-pattern-extent.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
UI_TIMEOUT=300
for chrome in floating docked; do
  cp "$MITCAD_TEST_WORK/extent.mitcad" "$MITCAD_TEST_WORK/extent-$chrome.mitcad"
  MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
    ui_run_app "sketch-pattern-extent-$chrome" --ui=qt --no-recovery --no-mcp "--chrome=$chrome" \
    --open "$MITCAD_TEST_WORK/extent-$chrome.mitcad"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the copies spread over the Extent and fill it by Fit to Extent, kept by Edit Pattern"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch Rectangular Pattern's Distance Type; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch Rectangular Pattern's Distance Type; evidence in $UI_OUT"
