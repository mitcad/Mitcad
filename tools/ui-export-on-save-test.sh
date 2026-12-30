#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/ExportOnSave.cpp app/files/ExportOnSave.hpp app/files/ExportOnSaveDialog.cpp app/files/ExportOnSaveDialog.hpp
# check-all sources: app/files/ExportOnSaveText.hpp app/files/ExportOnSaveWriter.cpp app/files/ExportOnSaveWriter.hpp
# check-all sources: app/files/MainWindowExportOnSave.cpp app/files/FileDialogs.cpp app/icons/export-on-save.svg
# check-all sources: app/browser/BrowserPanel.cpp core/model/src/document/export_on_save.rs core/model-api/src/export_on_save.rs core/ffi/src/export_on_save.rs
# check-all sources: tools/ui-scripts/export-on-save.mitcad-ui tools/ui-scripts/export-on-save-closing.mitcad-ui tools/ui-scripts/export-on-save.json
# Export on Save (mitcad#7241), on a private Xvfb display, on a design
# mitcad-cli makes from tools/ui-scripts/export-on-save.json:
#   1. Light: tools/ui-scripts/export-on-save.mitcad-ui (shared with the
#      Windows test; it says what it does): turned on, saved,
#      changed, saved, the folder changed, a folder that is write-protected
#      and its message.
#   2. Dark: tools/ui-scripts/export-on-save-closing.mitcad-ui with exports
#      that take long: the save ends at once, the design is edited and saved
#      meanwhile, Exit waits with Skip.
# The pictures of the window, the Browser's row, the details and the note at
# closing stay in build/ui-export-on-save-pictures (UI_PICTURES).
# Usage: tools/ui-export-on-save-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-export-on-save.XXXXXX") || exit 2
PICTURES=${UI_PICTURES:-$ROOT/build/ui-export-on-save-pictures}
mkdir -p "$PICTURES" "$WORK/light/exports" "$WORK/light/locked" "$WORK/dark"
trap 'ui_cleanup; chmod u+w "$WORK/light/locked"; rm -rf -- "${WORK:?}"' EXIT
"$CLI" run "$here/ui-scripts/export-on-save.json" --save "$WORK/light/bracket.mitcad" > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
echo '[{"cmd": "set_export_on_save", "formats": {"stl": {"refinement": "medium"}}}]' > "$WORK/on.json"
"$CLI" run "$WORK/on.json" --open "$WORK/light/bracket.mitcad" --save "$WORK/dark/bracket.mitcad" \
  > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
chmod a-w "$WORK/light/locked"
export MITCAD_TEST_SHOTS=$PICTURES
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME

# run_script <scheme> <script>: one start of MitCad, until it ends.
run_script() {
  export MITCAD_TEST_COLOR_SCHEME=$1 MITCAD_TEST_WORK=$WORK/$1
  MITCAD_TEST_INPUT=$here/ui-scripts/$2.mitcad-ui MITCAD_TEST_STEP_MS=70 \
    ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$MITCAD_TEST_WORK/bracket.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2>/dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail "export on save driver timed out ($2)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "MitCad failed ($2)"; exit 1; }
  UI_RUNNER=""
}

ui_start_display
run_script light export-on-save
ui_expect_log 'TestDriver: done' 'turned on, saved, changed, another folder and a write-protected one'
[ -z "$(ls -A "$WORK/light/locked")" ] || ui_fail 'something was written into the write-protected folder'

export MITCAD_TEST_JOB_SLEEP_MS='export on save=60000'
run_script dark export-on-save-closing
grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail 'a failed driver step (closing)'; }
ui_expect_log 'Export on Save: skipped at closing' 'Exit waited for the files, and Skip closed MitCad'
ui_expect_log 'Document windows closed: empty process registry' 'MitCad quit'
[ -z "$(find "$WORK/dark" -name '*.stl' -o -name '.mitcad-export*')" ] || {
  ls -A "$WORK/dark" >&2
  ui_fail 'a skipped export left something behind'
}
echo "PASS: export on save (pictures in $PICTURES)"
