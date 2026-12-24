#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowRevert.cpp app/files/FileCommands.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/files/Autosave.cpp app/MainWindow.cpp app/framework/CommandRegistry.cpp app/framework/TestDriverFiles.cpp
# check-all sources: tools/cli tools/ui-scripts/revert.mitcad-ui tools/ui-scripts/design-file-lock.json
# File › Revert (mitcad#6256, GitHub mitcad/Mitcad#1859) on macOS in the Qt
# frontend: the shared steps of tools/ui-revert-test.sh
# (tools/ui-scripts/revert.mitcad-ui).
# Usage: tools/ui-macos-revert-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-revert-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
work=$UI_OUT/files
rm -rf -- "${work:?}"
mkdir -p "$work"
"$cli" run "$here/ui-scripts/design-file-lock.json" --save "$work/part.mitcad" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log" >&2; echo 'FAIL: mitcad-cli: the design'; exit 1; }
cp "$work/part.mitcad" "$work/as-saved.mitcad"
echo 'no design' > "$work/damaged.mitcad"

# Autosave every 2 s for the test (into the run's own folder, ui_init).
MITCAD_TEST_WORK=$work MITCAD_TEST_AUTOSAVE_SECONDS=2 MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/revert.mitcad-ui \
  ui_run_app revert --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome=floating --open "$work/part.mitcad"
ui_expect_log '^TestDriver: done' 'Revert: Cancel, the design as saved, a file that cannot be read'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt File › Revert'
