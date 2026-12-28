#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowVisibility.cpp app/MainWindow.cpp
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/transparent-key.mitcad-ui tools/ui-scripts/transparent-key-restart.mitcad-ui
# check-all sources: tools/ui-scripts/transparent-key.json
# Transparent by a key (mitcad#7412; Cmd+T here) in the Qt frontend on
# macOS, as tools/ui-transparent-key-test.sh on Linux, with Cmd+T saved for
# Invert Visibility from before Transparent had a key: the shared steps
# tools/ui-scripts/transparent-key.mitcad-ui in the Floating layout, then
# tools/ui-scripts/transparent-key-restart.mitcad-ui in the Docked one on
# the same settings.
# Usage: tools/ui-macos-transparent-key-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-transparent-key-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=100
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/key.mitcad
"$cli" run "$here/ui-scripts/transparent-key.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run transparent-key.json' >&2; exit 1; }
mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
printf '[shortcuts]\nview.invert_visibility=Ctrl+T\n' > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
MITCAD_TEST_INPUT=$here/ui-scripts/transparent-key.mitcad-ui \
  ui_run_app transparent-key --ui=qt --chrome=floating --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Transparent: Body2, Part:1$' 'Cmd+T on a body and a component selected in the Browser'
ui_expect_log '^Transparent: Body1$' 'Cmd+T on a face, an edge and a vertex selected in the view'
ui_expect_log '^TestDriver: done' 'the earlier key, the selections, Undo and another key'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
MITCAD_TEST_INPUT=$here/ui-scripts/transparent-key-restart.mitcad-ui \
  ui_run_app transparent-key-restart --ui=qt --chrome=docked --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Transparent: Part:1$' 'the key given is kept over a restart'
ui_expect_log '^TestDriver: done' 'and cleared it does nothing'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step after the restart'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Transparent key'
