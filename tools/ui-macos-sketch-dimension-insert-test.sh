#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionPicks.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/ParameterPicker.cpp app/MainWindowParameterPicks.cpp app/MainWindowSelection.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-dimension-insert.mitcad-ui tools/ui-scripts/sketch-dimension-insert.json
# A click on a dimension of the edited sketch puts its parameter's name into
# the value field of a sketch command's panel that has the keyboard
# (mitcad#5999), in the Qt frontend on macOS, in the Floating and the
# Docked layout: the shared steps
# tools/ui-scripts/sketch-dimension-insert.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/sketch-dimension-insert.json). As
# tools/ui-sketch-dimension-insert-test.sh (Linux) and
# tools/ui-windows-sketch-dimension-insert-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-dimension-insert-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-dimension-insert}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-dimension-insert.json" --save "$MITCAD_TEST_WORK/insert.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-dimension-insert.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
UI_TIMEOUT=300
for chrome in floating docked; do
  cp "$MITCAD_TEST_WORK/insert.mitcad" "$MITCAD_TEST_WORK/insert-$chrome.mitcad"
  MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
    ui_run_app "sketch-dimension-insert-$chrome" --ui=qt --no-recovery --no-mcp "--chrome=$chrome" \
    --open "$MITCAD_TEST_WORK/insert-$chrome.mitcad"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a click on the dimension put its name into Spacing, and the pattern follows it"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch dimension's name into a sketch command panel's field; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch dimension's name into a sketch command panel's field; evidence in $UI_OUT"
