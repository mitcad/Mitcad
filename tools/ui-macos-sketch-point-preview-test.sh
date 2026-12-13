#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-point-preview.mitcad-ui tools/ui-scripts/sketch-point-preview.json
# The sketch Point tool shows the point a click would place under the
# pointer before the click (mitcad#4539) in the Qt frontend on macOS, as
# tools/ui-sketch-point-preview-test.sh (Linux): the shared steps
# tools/ui-scripts/sketch-point-preview.mitcad-ui on the design mitcad-cli
# makes from its .json. The preview follows the pointer at the snapped
# place, is not shown over an existing point, the click places the point
# where it showed, and it ends with the tool.
# Usage: bash tools/ui-macos-sketch-point-preview-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-point-preview}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
"$cli" run "$here/ui-scripts/sketch-point-preview.json" --save "$MITCAD_TEST_WORK/point-preview.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-point-preview.mitcad-ui \
  ui_run_app sketch-point-preview --ui=qt --no-recovery --no-mcp --chrome=floating \
  --open "$MITCAD_TEST_WORK/point-preview.mitcad"
ui_expect_log 'Point preview at \(-10, -10\)' 'the preview point follows the pointer over empty sketch plane'
ui_expect_log 'Point preview at \(10, -10\)' 'and moves with it'
ui_expect_log 'Added point p[0-9]+ at \(-20, 10\)' 'the click places the point where the preview showed it'
ui_expect_log 'TestDriver: done' 'the preview, the click and the end of the tool ran'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch Point tool preview; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch Point tool preview; evidence in $UI_OUT"
