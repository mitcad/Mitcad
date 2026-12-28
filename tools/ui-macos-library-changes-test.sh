#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/files/MainWindowPrint.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/document/library_changes.rs core/model/src/document/library_items.rs
# check-all sources: tools/ui-scripts/library-changes.mitcad-ui tools/ui-scripts/library-changes.json
# What a design's copy of a library process changes from it (mitcad#7111) on
# macOS in Qt, light and dark, the shared input script
# tools/ui-scripts/library-changes.mitcad-ui as
# tools/ui-library-changes-test.sh runs it on Linux: the marks, the tabs'
# numbers and the line on top, Changed only, one setting reset, Reset All,
# undo, the * in Send to Slicer's picker. The pictures stay in the output
# folder.
# Usage: tools/ui-macos-library-changes-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
# The design's process comes from the user's library, which is the run's own
# (ui_init's MITCAD_PRINT_LIBRARY_DIR).
"$2" run "$here/ui-scripts/library-changes.json" --save "$MITCAD_TEST_WORK/changes.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for scheme in light dark; do
  MITCAD_TEST_COLOR_SCHEME=$scheme MITCAD_TEST_STEP_MS=70 MITCAD_TEST_SETTLE_MS=150 \
    MITCAD_TEST_INPUT=$here/ui-scripts/library-changes.mitcad-ui \
    ui_run_app "library-changes-$scheme" --ui=qt --no-native-dialogs --no-recovery --no-mcp \
    --open "$MITCAD_TEST_WORK/changes.mitcad"
  ui_expect_log '^TestDriver: done' "$scheme: a copy's changes marked, listed, reset and undone"
  ui_expect_no_log 'TestDriver: FAIL' "$scheme: no failed driver assertion"
  if [ "$UI_FAILURES" -gt 0 ]; then ui_log_tail; exit 1; fi
done
echo "PASS: library changes in Qt on macOS (pictures in $MITCAD_TEST_WORK)"
