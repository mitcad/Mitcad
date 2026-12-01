#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/files/MainWindowFiles.cpp app/framework/CacheDiagnostics.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/status-items.mitcad-ui
# check-all sources: tools/ui-scripts/manage-commands.json
# The Docked status bar's three items in either layout (mitcad#2864, GitHub
# mitcad/Mitcad#919) in the Qt frontend on macOS, Floating and Docked, as
# tools/ui-status-items-test.sh on Linux: the shared steps
# tools/ui-scripts/status-items.mitcad-ui on two boxes that mitcad-cli
# makes, with Open in the current window. View › Message History is chosen
# in the menu bar of macOS (the driver's `menu`).
# Usage: tools/ui-macos-status-items-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-status-items-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
for name in boxes other; do
  "$cli" run "$here/ui-scripts/manage-commands.json" --save "$MITCAD_TEST_WORK/$name.mitcad" > "$UI_OUT/setup.log" 2>&1 ||
    { cat "$UI_OUT/setup.log"; echo "FAIL: mitcad-cli run manage-commands.json ($name)" >&2; exit 1; }
done
# New and Open replace the design, as the steps expect.
mkdir -p "$MITCAD_SETTINGS_DIR/nocodo.fi"
printf '\n[documents]\nopenInCurrentWindow=true\n' >> "$MITCAD_SETTINGS_DIR/nocodo.fi/Mitcad.ini"
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/status-items.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "status-items-$layout" --ui=qt --no-recovery --no-mcp --no-native-dialogs "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/boxes.mitcad"
  ui_expect_log '^TestDriver: done' "$layout: Recompute All's summary, Message History, Diagnostics"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed status items assertion"
  if [ "$layout" = docked ]; then
    ui_expect_log '^Message history button at ' "docked: the status bar's history button is still there"
  fi
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt status items in either layout'
