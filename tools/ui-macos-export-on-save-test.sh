#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/ExportOnSave.cpp app/files/ExportOnSave.hpp app/files/ExportOnSaveDialog.cpp app/files/ExportOnSaveDialog.hpp
# check-all sources: app/files/ExportOnSaveText.hpp app/files/ExportOnSaveWriter.cpp app/files/ExportOnSaveWriter.hpp
# check-all sources: app/files/MainWindowExportOnSave.cpp app/files/FileDialogs.cpp
# check-all sources: core/model/src/document/export_on_save.rs core/model-api/src/export_on_save.rs core/ffi/src/export_on_save.rs
# check-all sources: tools/ui-scripts/export-on-save.mitcad-ui tools/ui-scripts/export-on-save-closing.mitcad-ui tools/ui-scripts/export-on-save.json
# Export on Save (mitcad#7241) on macOS in Qt, the shared input scripts as
# tools/ui-export-on-save-test.sh runs them on Linux: light, turned on,
# saved, changed, another folder and a write-protected one; dark, exports
# that take long, Exit with Skip. The pictures stay in the output folder.
# Usage: tools/ui-macos-export-on-save-test.sh <app> <cli> <output>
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
export MITCAD_TEST_SHOTS=$UI_OUT
mkdir -p "$UI_OUT/files"
# The designs of this run in a folder of their own: an older run's stay.
WORK=$(mktemp -d "$UI_OUT/files/run.XXXXXX")
mkdir -p "$WORK/light/exports" "$WORK/light/locked" "$WORK/dark"
"$2" run "$here/ui-scripts/export-on-save.json" --save "$WORK/light/bracket.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
echo '[{"cmd": "set_export_on_save", "formats": {"stl": {"refinement": "medium"}}}]' > "$WORK/on.json"
"$2" run "$WORK/on.json" --open "$WORK/light/bracket.mitcad" --save "$WORK/dark/bracket.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
chmod a-w "$WORK/light/locked"

MITCAD_TEST_COLOR_SCHEME=light MITCAD_TEST_WORK=$WORK/light MITCAD_TEST_STEP_MS=70 MITCAD_TEST_SETTLE_MS=150 \
  MITCAD_TEST_INPUT=$here/ui-scripts/export-on-save.mitcad-ui \
  ui_run_app export-on-save-light --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$WORK/light/bracket.mitcad"
chmod u+w "$WORK/light/locked"
ui_expect_log '^TestDriver: done' 'turned on, saved, changed, another folder and a write-protected one'
ui_expect_no_log 'TestDriver: FAIL' 'no failed driver assertion'
if [ "$UI_FAILURES" -gt 0 ]; then ui_log_tail; exit 1; fi

MITCAD_TEST_COLOR_SCHEME=dark MITCAD_TEST_WORK=$WORK/dark MITCAD_TEST_STEP_MS=70 MITCAD_TEST_SETTLE_MS=150 \
  MITCAD_TEST_JOB_SLEEP_MS='export on save=60000' \
  MITCAD_TEST_INPUT=$here/ui-scripts/export-on-save-closing.mitcad-ui \
  ui_run_app export-on-save-dark --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$WORK/dark/bracket.mitcad"
ui_expect_log '^Export on Save: skipped at closing' 'Exit waited for the files, and Skip closed MitCad'
ui_expect_no_log 'TestDriver: FAIL' 'no failed driver assertion at closing'
if [ "$UI_FAILURES" -gt 0 ]; then ui_log_tail; exit 1; fi
if [ -n "$(find "$WORK/dark" -name '*.stl' -o -name '.mitcad-export*')" ]; then
  echo "FAIL: a skipped export left something behind: $(ls -A "$WORK/dark")" >&2
  exit 1
fi
echo "PASS: export on save in Qt on macOS (pictures in $UI_OUT)"
