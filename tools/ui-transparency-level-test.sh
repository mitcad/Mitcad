#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/TransparencyPreference.cpp app/view/TransparencyPreference.hpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindowContextMenu.cpp tools/cli
# check-all sources: app/browser/BrowserController.cpp app/framework/SettingsTransfer.cpp
# check-all sources: tools/ui-scripts/transparency-level.mitcad-ui tools/ui-scripts/transparency-level-restart.mitcad-ui
# check-all sources: tools/ui-scripts/transparency-level.json
# Preferences › 3D View › Default transparency (mitcad#3250, GitHub
# mitcad/Mitcad#898) through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/transparency-level.json: two bodies in the root, a
# component with a body and a nested one with another). First start,
# Floating, a fresh profile (tools/ui-scripts/transparency-level.mitcad-ui):
# 75 % by default, from the view's and the Browser's context menus on a
# body and a component occurrence with nested contents; 95 % and 5 % drawn
# at once on the bodies already transparent, none see-through in Wireframe,
# the level kept by undo and redo of the toggle. Second start, Docked, the
# same settings (transparency-level-restart.mitcad-ui): 5 % kept, Restore
# Defaults of the 3D View group back to 75 %, drawn at once.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-transparency-level-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design in build/ui-transparency-level/ (overwritten by the next run).
work=$root/build/ui-transparency-level
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/transparency-level.json" --save "$work/level.mitcad" || exit 1
ui_start_display

# run <script> <layout>: the script's start, to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$work/level.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "transparency level driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
}

echo "=== First start, Floating"
run transparency-level floating
ui_expect_log 'View transparent faces: 1 body at 75%' 'Body1 from the view menu drawn at 75 % by default'
ui_expect_log 'View transparent faces: 3 bodies at 75%' 'Outer:1 from its Browser row: its body and the nested one at 75 %'
ui_expect_log 'Preferences: default transparency 95%' '95 % saved'
ui_expect_log 'View transparent faces: 3 bodies at 95%' 'the transparent bodies drawn at 95 % at once'
ui_expect_log 'View transparent faces: none' 'Wireframe draws none see-through'
ui_expect_log 'Redo: Make Outer:1 Transparent' 'undo and redo of the toggle keep the level'
ui_expect_log 'Preferences: default transparency 5%' '5 % saved'
ui_expect_log 'View transparent faces: 3 bodies at 5%' 'the transparent bodies drawn at 5 % at once'
ui_expect_log 'TestDriver: done' 'the first start ran to its end'

echo "=== Second start, Docked"
run transparency-level-restart docked
ui_expect_log 'View transparent faces: 2 bodies at 5%' 'the kept 5 % drawn after the restart'
ui_expect_log 'Preferences: restore defaults, current group: view3d' 'Restore Defaults of the 3D View page'
ui_expect_log 'View transparent faces: 2 bodies at 75%' 'the defaults restored: 75 % drawn at once'
ui_expect_log 'TestDriver: done' 'kept across the restart, the default restored'
ui_finish 'UI transparency level'
