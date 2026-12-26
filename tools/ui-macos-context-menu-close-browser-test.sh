#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/DocumentFrame.cpp app/framework/Dialogs.cpp
# check-all sources: app/framework/MenuSort.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverPointer.cpp
# check-all sources: app/framework/TestDriverDocumentWindows.cpp tools/cli
# check-all sources: tools/ui-scripts/context-menu-close-browser.mitcad-ui
# check-all sources: tools/ui-scripts/context-menu-fits.json tools/ui-scripts/context-menu-fits-bracket.json
# check-all sources: tools/ui-scripts/panel-message-top.json tools/ui-scripts/sketch-circle-size.json
# A design closed while a menu of its Browser or its timeline is open
# (mitcad#6568, GitHub mitcad/Mitcad#1923: MitCad 0.87.0 aborted with
# "pointer being freed was not allocated") on macOS, in the Qt frontend's
# Floating layout: the shared script of
# tools/ui-context-menu-close-browser-test.sh.
# Usage: tools/ui-macos-context-menu-close-browser-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-context-menu-close-browser}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
# Bracket.mitcad before menus.mitcad, which links it from its folder.
for design in panel-message-top:part sketch-circle-size:circles context-menu-fits-bracket:Bracket \
  context-menu-fits:menus; do
  (cd "$UI_OUT/files" && "$cli" run "$here/ui-scripts/${design%%:*}.json" \
    --save "$UI_OUT/files/${design##*:}.mitcad") > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    exit 1
  }
done
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG

logs=$(mktemp -d "$UI_OUT/logs.XXXXXX")
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=70 MITCAD_DEBUG_LOG_DIR=$logs \
  MITCAD_TEST_INPUT=$here/ui-scripts/context-menu-close-browser.mitcad-ui \
  ui_run_app context-menu-close-browser --ui=qt --no-recovery --no-mcp --chrome=floating \
  --open "$UI_OUT/files/part.mitcad"
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q 'TestDriver: done' "$UI_LOG_FILE"; then
  ui_fail 'the driver reached its end: MitCad did not quit'
fi
ui_expect_log '^Document windows closed: empty process registry$' 'MitCad quit with a Browser menu open'
ui_expect_log '^Document tab closed: ' "the tab's × closed the design with its Link submenu open"
ui_expect_log '^TestDriver: closing the window ' \
  "the window's close button closed the design with its submenu open"
session=$(ls "$logs"/session-*.log 2> /dev/null | head -1)
if [ -n "$session" ] && tail -1 "$session" | grep -q '^--- The session ended: '; then
  ui_pass 'the session ended cleanly'
else
  ui_fail "the session log has no clean end: ${session:-none in $logs}"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt closing a design with a Browser or timeline menu open'
