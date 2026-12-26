#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/WindowManager.cpp app/framework/MenuBarReveal.cpp app/framework/MenuBarReveal.hpp
# check-all sources: app/MainWindow.cpp app/ViewerVisibility.cpp app/framework/TestDriverDocumentWindows.cpp
# check-all sources: tools/ui-scripts/window-minimize-key.mitcad-ui tools/ui-scripts/panel-message-top.json tools/cli
# Ctrl+M minimizes the window with the menu bar hidden, also after designs
# were opened, modified and closed (mitcad#6771): the Window menu is filled
# again each time, and its Minimize stays the one action with the key.
#   1. tools/ui-scripts/window-minimize-key.mitcad-ui does that and changes
#      the command layout; after each, exactly one shown action of the
#      design window has Ctrl+M, the menu's present Minimize. It stays.
#   2. The real key (xdotool), through Qt's own shortcuts, which run nothing
#      when two actions have the key: the window is minimized.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-window-minimize-key-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-window-minimize-key
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/first.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/window-minimize-key.mitcad-ui
export MITCAD_LOG_SHORTCUTS=1 # ui_key_ready
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/first.mitcad"
for _ in $(seq 1 400); do
  grep -q '^TestDriver: \(done\|FAIL\)' "$UI_LOG" && break
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
grep -q '^TestDriver: done .*staying' "$UI_LOG" || {
  cat "$UI_LOG" >&2
  ui_fail "the script did not reach its end ($(grep -m1 'TestDriver: FAIL' "$UI_LOG"))"
  exit 1
}
echo "ok   Ctrl+M is the key of one action, the Window menu's present Minimize"

ui_key_ready
ui_mark
ui_step "Ctrl+M" ui_key ctrl+m
ui_expect_new_start "Document window minimized" "Ctrl+M minimizes the window"
ui_crashed && ui_fail "MitCad ended during the test"
ui_stop_app
ui_finish 'UI Ctrl+M with the menu bar hidden'
