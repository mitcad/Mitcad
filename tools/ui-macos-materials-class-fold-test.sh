#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print/MaterialsDialog.cpp app/print/PrintLibrary.cpp app/commands/MaterialCommands.cpp
# check-all sources: app/browser/BrowserController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/materials-class-fold.mitcad-ui
# The Materials window's classes fold and open by their arrows
# (mitcad#3179, GitHub #938) on macOS, as
# tools/ui-materials-class-fold-test.sh on Linux: the shared steps
# tools/ui-scripts/materials-class-fold.mitcad-ui in the Qt frontend (the
# Material tool's Material Library…, This design's FDM Plastics folded by
# its arrow, kept folded across a refresh, opened by a search with its
# matches and folded again when the search is cleared, then opened by its
# arrow); the pictures stay in the output folder.
# Usage: tools/ui-macos-materials-class-fold-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-materials-class-fold-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/materials-class-fold.json" --save "$UI_OUT/files/fold.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
export MITCAD_PRINT_LIBRARY_DIR=$UI_OUT/files/print-library
export MITCAD_TEST_WORK=$UI_OUT/files
MITCAD_TEST_INPUT=$here/ui-scripts/materials-class-fold.mitcad-ui MITCAD_TEST_STEP_MS=70 MITCAD_TEST_SETTLE_MS=150 \
  ui_run_app materials-class-fold --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$UI_OUT/files/fold.mitcad"
ui_expect_log 'Materials class This design › FDM Plastics collapsed' 'the arrow folded FDM Plastics'
ui_expect_log 'Materials class This design › FDM Plastics expanded' 'the arrow opened it again'
ui_expect_log '^TestDriver: done' 'materials class folding steps completed'
ui_expect_no_log 'TestDriver: FAIL' 'no failed materials class fold assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Materials class folding'
