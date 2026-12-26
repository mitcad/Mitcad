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
# "pointer being freed was not allocated" when the design's window went in
# the event loop of its Browser's context menu) through the real UI, in the
# Floating layout, the shared input script (also run by the macOS and the
# Windows test) on designs that mitcad-cli makes: File › Close, the tab's ×,
# another design opened in the same window, a window's close button and Quit,
# with a Browser row's menu, its Link, Pose or Move to Folder submenu or the
# timeline's menu open. The menu closes with its design, no popup is left,
# the other design stays usable and the session ends cleanly.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-context-menu-close-browser-test.sh
set -uo pipefail
export UI_SCREEN_WIDTH=1920 UI_SCREEN_HEIGHT=1080
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-context-menu-close-browser.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/part.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-circle-size.json" --save "$work/circles.mitcad" || exit 1
"$cli" run "$here/ui-scripts/context-menu-fits-bracket.json" --save "$work/Bracket.mitcad" || exit 1
(cd "$work" && "$cli" run "$here/ui-scripts/context-menu-fits.json" --save "$work/menus.mitcad") || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/context-menu-close-browser.mitcad-ui
export MITCAD_DEBUG_LOG_DIR=$work/logs
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG
ui_start_display

ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/part.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'MitCad failed'; exit 1; }
UI_RUNNER=""
grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail 'a failed driver step'; exit 1; }
grep -q 'TestDriver: done' "$UI_LOG" && ui_fail "the driver reached its end: MitCad did not quit"
ui_expect_log 'Document windows closed: empty process registry' 'MitCad quit with a Browser menu open'
ui_expect_log 'Document tab closed: ' "the tab's × closed the design with its Link submenu open"
ui_expect_log 'TestDriver: closing the window ' "the window's close button closed the design with its submenu open"
session=$(ls "$MITCAD_DEBUG_LOG_DIR"/session-*.log 2> /dev/null | head -1)
[ -n "$session" ] || ui_fail "no session log in $MITCAD_DEBUG_LOG_DIR"
[ -n "$session" ] && { tail -1 "$session" | grep -q '^--- The session ended: ' ||
  ui_fail "the session log's last line: $(tail -1 "$session")"; }
ui_finish 'UI closing a design with a Browser or timeline menu open'
