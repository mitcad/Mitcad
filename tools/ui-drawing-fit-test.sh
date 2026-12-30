#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/drawings/MainWindowDrawings.cpp
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/framework/CommandRegistry.cpp tools/ui-scripts/drawing-blank-sheet.json tools/cli
# Fit an A1 drawing sheet again after zooming and panning it (mitcad#4945).
# Use the window's shortcut (F6 or the saved custom key), View menu,
# command search, drawing bar and middle-button double-click on Xvfb.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-fit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
jq 'map(if .cmd == "add_drawing" then .size = "A1" else . end)' \
  "$here/ui-scripts/drawing-blank-sheet.json" > "$work/sheet.json" || exit 1
"$cli" run "$work/sheet.json" --save "$work/sheet.mitcad" || exit 1

sheet_pose() { grep '^Drawing sheet origin ' "$UI_LOG" | tail -1; }

move_away() {
  local x y zoomed
  read -r x y <<< "$(ui_view_at 50 55)"
  xdotool mousemove "$x" "$y" click --repeat 3 4
  ui_sync
  zoomed=$(sheet_pose)
  [ "${zoomed##* zoom }" != "${fitted##* zoom }" ] || ui_fail "the wheel did not zoom the sheet"

  ui_apart "$x" "$y"
  xdotool mousedown 2 mousemove $((x + 80 * UI_SCALE)) $((y + 40 * UI_SCALE))
  ui_sync
  xdotool mouseup 2
  ui_sync
  [ "$(sheet_pose)" != "$zoomed" ] || ui_fail "the middle-button drag did not pan the sheet"
}

fit_from_menu() {
  ui_click_logged "Menu bar button"
  ui_expect_new "Context menu: File | Edit | View" "the menu bar's commands"
  ui_menu_choose "View" "Fit"
}

fit_from_middle_button() {
  local at
  at=$(ui_view_at 50 55) || ui_failed_within "$at"
  xdotool mousemove $at click --repeat 2 --delay 80 2
}

check_fit() {
  local entry=$1
  shift
  move_away
  ui_mark
  ui_step "$entry" "$@"
  ui_expect_new "$fitted" "$entry restored the whole sheet to its fitted origin and zoom"
  if grep -Eq '^(Drawing closed|Fit: )' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
    ui_fail "$entry used the hidden 3D view or closed the drawing"
  fi
}

check_layout() {
  local layout=$1 key=$2 fitted
  ui_start_app --ui=qt --chrome="$layout" --no-mcp --open "$work/sheet.mitcad"
  ui_expect_log "Opened $work/sheet.mitcad" "$layout: the design opened"
  ui_mark
  ui_step "$layout: open Drawing1" ui_double_click_logged "Browser Root/Drawings/Drawing1"
  ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "$layout: the drawing opened"
  ui_expect_new "Drawing Edit Parameters at " "$layout: Edit Parameters is on the drawing bar"
  ui_expect_new "Drawing Fit at " "$layout: Fit is on the same bar"
  ui_wait_idle
  ui_sync
  fitted=$(sheet_pose)
  [ -n "$fitted" ] || ui_fail "$layout: no fitted sheet position"

  check_fit "$layout: $key" ui_key "$key"
  check_fit "$layout: View menu's Fit" fit_from_menu
  check_fit "$layout: command search's Fit" ui_command "Fit"
  check_fit "$layout: the drawing bar's Fit" ui_click_logged "Drawing Fit"
  check_fit "$layout: middle-button double-click" fit_from_middle_button
  check_fit "$layout: Home" ui_key Home
  ui_stop_app
}

ui_start_display
check_layout floating F6
# Apply a key through the same setting as Keyboard Shortcuts for the Docked run:
# F7, a key no command has: not one of the 2D drafting's toggle keys (F3,
# F8, F10, F11), which the drawing's sheet takes before the window's
# shortcuts (DraftSnapToggles, mitcad#5618), and not F9, Send Feedback on a
# Region's, which a saved Fit on it conflicts with and disables.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '\n[shortcuts]\nview.fit=F7\n' >> "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
if ui_layout_part docked; then
  check_layout docked F7
fi
ui_finish "Fit the drawing sheet"
