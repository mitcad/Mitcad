#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/Sketch3dPalette.cpp app/sketch/Sketch3dPalette.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/framework/HistoryKeys.cpp app/framework/HistoryKeys.hpp app/framework/KeyPosition.cpp
# check-all sources: app/framework/ShortcutSequenceWait.cpp app/MainWindow.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-field-undo.mitcad-ui tools/ui-scripts/sketch-field-undo.json
# Undo and Redo by their keys while a drawing tool's value field has the
# keyboard (mitcad#7294) in the Qt frontend on macOS, as
# tools/ui-sketch-field-undo-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-field-undo.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/sketch-field-undo.json).
# Usage: tools/ui-macos-sketch-field-undo-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-field-undo-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/field-undo.mitcad
"$cli" run "$here/ui-scripts/sketch-field-undo.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run sketch-field-undo.json' >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-field-undo.mitcad-ui \
  ui_run_app sketch-field-undo --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^TestDriver: done' 'Undo and Redo by their keys over an untouched value field'
ui_expect_no_log 'TestDriver: FAIL' 'no failed sketch field undo assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Undo and Redo by their keys over an untouched value field'
