#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DesignWindows.cpp app/framework/DesignWindows.hpp app/ViewerVisibility.cpp
# check-all sources: app/DocumentFrame.cpp app/WindowManager.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/ParametersDialog.cpp app/print/MaterialsDialog.cpp tools/cli
# check-all sources: app/MainWindowPanelLayouts.cpp app/framework/TestDriver.cpp app/framework/WindowStyle.cpp
# check-all sources: tools/ui-scripts/design-tab-windows.mitcad-ui tools/ui-scripts/parameters-window-place.json
# check-all sources: tools/ui-scripts/parameter-tabs.json
# A design's modeless windows go and come with its tab, and an open
# Parameters window shows the design in sight (mitcad#6691, GitHub
# mitcad/Mitcad#1932) in the Qt frontend on macOS, as
# tools/ui-design-tab-windows-test.sh on Linux: the shared steps
# tools/ui-scripts/design-tab-windows.mitcad-ui, Floating, then Docked.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-design-tab-windows-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-design-tab-windows-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK/projects"
"$cli" run "$here/ui-scripts/parameters-window-place.json" --save "$MITCAD_TEST_WORK/bracket.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run parameters-window-place.json' >&2; exit 1; }
"$cli" run "$here/ui-scripts/parameter-tabs.json" --save "$MITCAD_TEST_WORK/screws.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run parameter-tabs.json' >&2; exit 1; }
export MITCAD_PROJECTS_DIR=$MITCAD_TEST_WORK/projects
export MITCAD_START_PAGE=1
# The designs in one frame's tabs, as app.ui-macos-document-frames.
export MITCAD_TEST_DOCUMENT_FRAMES=1
for chrome in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/design-tab-windows.mitcad-ui \
    ui_run_app "design-tab-windows-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome"
  ui_expect_log '^TestDriver: done' "$chrome: the windows go with the tab of their design"
  ui_expect_no_log '^TestDriver: FAIL' "$chrome: no failed driver assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS windows of a design go with its tab'
