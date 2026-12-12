#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Cursors.cpp app/framework/Cursors.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchTool.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dController.hpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/construction-cursor.mitcad-ui tools/ui-scripts/construction-cursor.json tools/cli
# Construction (X) at the sketch cursor on macOS (mitcad#3652): the shared
# input script of tools/ui-construction-cursor-test.sh at the screen's own
# device pixel ratio, in the Floating and the Docked layout, with Sketch
# precision cross at its default (off, mitcad#4442: the badges beside the
# arrow).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-construction-cursor-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/construction-cursor.json" --save "$MITCAD_TEST_WORK/cursor.mitcad" || exit 1
for layout in floating docked; do
  cp "$MITCAD_TEST_WORK/cursor.mitcad" "$MITCAD_TEST_WORK/cursor-$layout.mitcad"
  MITCAD_TEST_INPUT=$here/ui-scripts/construction-cursor.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "construction-cursor-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/cursor-$layout.mitcad"
  # Sketch precision cross off by default (mitcad#4442): the arrow, the
  # badges beside it.
  ui_expect_log '^Sketch cursor: arrow, icon line, construction$' \
    "Line's arrow with the construction badge ($layout)"
  ui_expect_log '^Sketch cursor: arrow, icon point$' \
    "Point's arrow without the badge ($layout)"
  ui_expect_log '^TestDriver: done' "the badge follows Construction (X) ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed step ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Construction (X) at the sketch cursor on macOS'
