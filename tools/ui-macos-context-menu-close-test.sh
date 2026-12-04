#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/MainWindowStart.cpp app/framework/Dialogs.cpp
# check-all sources: app/DocumentFrame.cpp app/files/MainWindowFiles.cpp app/framework/TestDriverDocumentWindows.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/context-menu-close.mitcad-ui
# check-all sources: tools/ui-scripts/context-menu-close-last.mitcad-ui tools/ui-scripts/panel-message-top.json
# check-all sources: tools/ui-scripts/sketch-circle-size.json
# A design closed while its menu is open (mitcad#3341, GitHub
# mitcad/Mitcad#1122: MitCad 0.78.0 aborted with "pointer being freed was
# not allocated" when the design's window went with its 3D View menu open)
# on macOS, in the Qt frontend's Floating layout, the shared scripts of
# tools/ui-context-menu-close-test.sh:
#   1. context-menu-close.mitcad-ui: File › Close, the tab's ×, File › Close
#      with a sketch tool's own menu and a window's close button, each with
#      the closing design's menu open; the menu closes with its design, no
#      popup is left and the other design stays usable; then Quit with a
#      design's menu open quits MitCad cleanly.
#   2. context-menu-close-last.mitcad-ui: with Quit MitCad when the last
#      design is closed on, File › Close of the only design with its menu
#      and the menu's Solid submenu open quits MitCad cleanly.
# Usage: tools/ui-macos-context-menu-close-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-context-menu-close}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
for design in panel-message-top:part sketch-circle-size:circles; do
  "$cli" run "$here/ui-scripts/${design%%:*}.json" --save "$UI_OUT/files/${design##*:}.mitcad" \
    > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    exit 1
  }
done
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG

# run_script <script>: the shared script on part.mitcad in the Floating
# layout, which ends with MitCad quitting before the driver's end.
run_script() {
  local logs=$UI_OUT/logs-$1
  rm -rf "$logs"
  MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=70 MITCAD_DEBUG_LOG_DIR=$logs \
    MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui \
    ui_run_app "$1" --ui=qt --no-recovery --no-mcp --chrome=floating --open "$UI_OUT/files/part.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($1)"
  if grep -q 'TestDriver: done' "$UI_LOG_FILE"; then
    ui_fail "the driver reached its end: MitCad did not quit ($1)"
  fi
  ui_expect_log '^Document windows closed: empty process registry$' "MitCad quit ($1)"
  local session
  session=$(ls "$logs"/session-*.log 2> /dev/null | head -1)
  if [ -n "$session" ] && tail -1 "$session" | grep -q '^--- The session ended: '; then
    ui_pass "the session ended cleanly ($1)"
  else
    ui_fail "the session log has no clean end: ${session:-none in $logs} ($1)"
  fi
}

run_script context-menu-close
closed=$(grep -c '^Context menu closed: its design closed$' "$UI_LOG_FILE")
if [ "${closed:-0}" -ge 4 ]; then
  ui_pass "the open menu closed with its design ($closed times)"
else
  ui_fail "the open menu closed with its design ${closed:-0} times, not at least 4"
fi
ui_expect_log '^Document tab closed: ' "the tab's × closed the design with its menu open"
ui_expect_log '^TestDriver: closing the window ' "the window's close button closed the design with its menu open"
ui_expect_log '^Orbit center cleared$' "the other design's menu ran its choice after the closes"

run_script context-menu-close-last
ui_expect_log '^Last design closed: quitting$' 'the last design closed with its menu open, the preference on'
ui_expect_log '^Context menu closed: its design closed$' 'the open menu closed with the last design'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt closing a design with its menu open'
