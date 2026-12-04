#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/MainWindowStart.cpp app/framework/Dialogs.cpp
# check-all sources: app/DocumentFrame.cpp app/files/MainWindowFiles.cpp app/framework/TestDriverDocumentWindows.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/context-menu-close.mitcad-ui
# check-all sources: tools/ui-scripts/context-menu-close-last.mitcad-ui tools/ui-scripts/panel-message-top.json
# check-all sources: tools/ui-scripts/sketch-circle-size.json
# A design closed while its menu is open (mitcad#3341, GitHub
# mitcad/Mitcad#1122) through the real UI, in the Floating layout, the
# shared input scripts (also run by tools/ui-macos-context-menu-close-test.sh)
# on a cube and a sketch that mitcad-cli makes:
#   1. context-menu-close.mitcad-ui: File › Close, the tab's ×, File › Close
#      with a sketch tool's own menu and a window's close button, each with
#      the closing design's menu open; the menu closes with its design, no
#      popup is left and the other design stays usable; then Quit with a
#      design's menu open quits MitCad cleanly.
#   2. context-menu-close-last.mitcad-ui: with Quit MitCad when the last
#      design is closed on, File › Close of the only design with its menu
#      and the menu's Solid submenu open quits MitCad cleanly.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-context-menu-close-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-context-menu-close.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/part.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-circle-size.json" --save "$work/circles.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG
ui_start_display

# run_script <script>: the shared script on part.mitcad in the Floating
# layout, which ends with MitCad quitting before the driver's end.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  export MITCAD_DEBUG_LOG_DIR=$work/logs-$1
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/part.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "MitCad failed ($1)"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "a failed driver step ($1)"; exit 1; }
  grep -q 'TestDriver: done' "$UI_LOG" && ui_fail "the driver reached its end: MitCad did not quit ($1)"
  ui_expect_log 'Document windows closed: empty process registry' "MitCad quit ($1)"
  session=$(ls "$MITCAD_DEBUG_LOG_DIR"/session-*.log 2> /dev/null | head -1)
  [ -n "$session" ] || ui_fail "no session log in $MITCAD_DEBUG_LOG_DIR ($1)"
  [ -n "$session" ] && { tail -1 "$session" | grep -q '^--- The session ended: ' ||
    ui_fail "the session log's last line: $(tail -1 "$session") ($1)"; }
  echo "ok   the session ended cleanly ($1)"
}

run_script context-menu-close
closed=$(grep -c '^Context menu closed: its design closed$' "$UI_LOG")
[ "${closed:-0}" -ge 4 ] || ui_fail "the open menu closed with its design ${closed:-0} times, not at least 4"
ui_expect_log 'Document tab closed: ' "the tab's × closed the design with its menu open"
ui_expect_log 'TestDriver: closing the window ' "the window's close button closed the design with its menu open"
ui_expect_log 'Orbit center cleared' "the other design's menu ran its choice after the closes"
run_script context-menu-close-last
ui_expect_log 'Last design closed: quitting' 'the last design closed with its menu open, the preference on'
ui_expect_log 'Context menu closed: its design closed' 'the open menu closed with the last design'
ui_finish 'UI closing a design with its menu open'
