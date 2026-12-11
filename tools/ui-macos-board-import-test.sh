#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files core/pcb core/model/src/document/board_design.rs core/model/src/document/board_link.rs
# check-all sources: core/model-api/src/boards.rs tools/ui-scripts/board-import.mitcad-ui
# Circuit boards from .kicad_pcb files (mitcad#2648) on macOS in Qt, as
# tools/ui-board-import-test.sh on Linux: the shared input script
# tools/ui-scripts/board-import.mitcad-ui on the reader's sample board
# (written for the tests): File > Import of it into a new design asks
# Insert Board, whose defaults link the board with its three parts, boxes
# standing for their models; Board Options… on its Browser row reads it
# again with its silkscreen (mitcad#2847); undo takes both back.
# Usage: tools/ui-macos-board-import-test.sh <app> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-board-import-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
ui_fixture_documents
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
cp "$root/core/pcb/testdata/sample.kicad_pcb" "$MITCAD_TEST_WORK/sample.kicad_pcb" ||
  { echo 'FAIL: the sample board' >&2; exit 1; }

MITCAD_TEST_INPUT=$here/ui-scripts/board-import.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app board-import --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^TestDriver: done' 'File > Import of a .kicad_pcb board: Insert Board links it with its parts'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Insert Board step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Insert Board'
