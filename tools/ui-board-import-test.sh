#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files core/pcb core/model/src/document/board_design.rs core/model/src/document/board_link.rs
# check-all sources: core/model-api/src/boards.rs tools/ui-scripts/board-import.mitcad-ui
# Circuit boards from .kicad_pcb files (mitcad#2648) through the real UI,
# the shared input script tools/ui-scripts/board-import.mitcad-ui (also run
# by tools/ui-windows-board-import-test.ps1 and
# tools/ui-macos-board-import-test.sh) on the reader's sample board (written
# for the tests): File › Import of it into a new design asks Insert Board,
# whose defaults link the board with its three parts, boxes standing for
# their models, which are not there; Board Options… on its Browser row
# reads it again with its silkscreen (mitcad#2847); undo takes both back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-board-import-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-board-import.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
cp "$root/core/pcb/testdata/sample.kicad_pcb" "$work/sample.kicad_pcb" ||
  { ui_fail 'the sample board'; exit 1; }

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/board-import.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Insert Board driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'File > Import of a .kicad_pcb board: Insert Board links it with its parts'
ui_finish 'UI Insert Board'
