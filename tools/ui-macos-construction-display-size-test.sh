#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/framework/CommandSession.cpp app/MainWindowOrigin.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp app/OcctViewer.cpp
# check-all sources: core/model/src/document/browser.rs core/model/src/document/datums.rs core/model-api/src/lib.rs
# check-all sources: tools/ui-scripts/construction-display-size.mitcad-ui tools/ui-scripts/construction-display-size.json
# A construction plane's and axis's Display Size and Keep Screen Size
# (mitcad#4634) in the Qt frontend on macOS, as
# tools/ui-construction-display-size-test.sh on Linux: the shared steps
# tools/ui-scripts/construction-display-size.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/construction-display-size.json).
# Usage: tools/ui-macos-construction-display-size-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-construction-display-size-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/construction-display-size.mitcad
"$cli" run "$here/ui-scripts/construction-display-size.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run construction-display-size.json' >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/construction-display-size.mitcad-ui MITCAD_TEST_STEP_MS=50 MITCAD_LOG_PICKS=1 \
  ui_run_app construction-display-size --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Datum F2 drawn 5000 x 5000 mm [(]display_size[)]$' "the panel's Display Size set the plane's size"
ui_expect_log '^Keep Screen Size of Plane1: on$' 'Keep Screen Size in the Browser row'
ui_expect_log '^Datum F2 drawn 80 px on the screen' 'the plane drawn at a size on the screen'
ui_expect_log '^Keep Screen Size of Plane1: off$' 'Keep Screen Size switched off'
ui_expect_log '^Keep Screen Size of Bracket Plane: on$' "Keep Screen Size on a placed component's plane"
ui_expect_log '^Datum F6 drawn 80 px on the screen' "a placed component's axis drawn at a size on the screen"
ui_expect_log '^Datum F2 drawn 80 px on the screen [(]Keep Screen Size; 50000 mm when off[)]$' 'Keep Screen Size with a Display Size'
ui_expect_log '^Datum F2 drawn 50000 x 50000 mm [(]display_size[)]$' 'the saved Display Size after reopening and switching off'
ui_expect_log '^TestDriver: done' 'Display Size and Keep Screen Size'
ui_expect_no_log 'TestDriver: FAIL' 'no failed construction display size assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt construction display size'
