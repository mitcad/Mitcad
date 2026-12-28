#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/files/MainWindowPrint.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/document/library_changes.rs core/model/src/document/library_items.rs core/model-api/src/print_profiles.rs
# What a design's copy of a library process changes from it (mitcad#7111),
# on a private Xvfb display: the test driver's script
# tools/ui-scripts/library-changes.mitcad-ui (shared with the Windows test;
# it says what it does: the marks, the tabs' numbers and the line on top,
# Changed only, one setting reset, Reset All, undo, the * in Send to
# Slicer's picker) on a design mitcad-cli makes from
# tools/ui-scripts/library-changes.json, once in the light and once in the
# dark color scheme (Qt's GTK platform theme, as tools/ui-theme-test.sh).
# The pictures of the manager with changes stay in
# build/ui-library-changes-pictures (UI_PICTURES):
# library-changes-<scheme>-changed.png and -changed-only.png. To look for in
# them: the changed names bold in the text color, a neutral arrow beside
# their fields in one column, the fields' column unmoved, the gray notes
# whole.
# Usage: tools/ui-library-changes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-library-changes.XXXXXX")
PICTURES=${UI_PICTURES:-$ROOT/build/ui-library-changes-pictures}
mkdir -p "$PICTURES"
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The user's library in the test's own folder, where the design's process
# comes from.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
"$CLI" run "$here/ui-scripts/library-changes.json" --save "$WORK/changes.mitcad" > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
export MITCAD_TEST_WORK=$PICTURES
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
ui_start_display
for scheme in light dark; do
  MITCAD_TEST_COLOR_SCHEME=$scheme MITCAD_TEST_INPUT=$here/ui-scripts/library-changes.mitcad-ui \
    MITCAD_TEST_STEP_MS=70 ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$WORK/changes.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2>/dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail "library changes driver timed out ($scheme)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$scheme: a copy's changes marked, listed, reset and undone"
done
echo "PASS: library changes (pictures in $PICTURES)"
