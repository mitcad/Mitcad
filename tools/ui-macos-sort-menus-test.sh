#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MenuSort.cpp app/framework/MenuSort.hpp app/framework/Ribbon.cpp
# check-all sources: app/framework/Dialogs.cpp app/MainWindow.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/view/ViewController.cpp tools/ui-scripts/sort-menus.mitcad-ui
# check-all sources: tools/ui-scripts/sort-menus-language.mitcad-ui tools/ui-scripts/sort-menus-off.mitcad-ui
# check-all sources: tools/ui-scripts/sort-menus-check.py tools/ui-scripts/panel-message-top.json tools/cli
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserMaterialMenu.cpp
# check-all sources: app/view/NavigationBar.cpp tools/ui-scripts/sort-menus-styles.mitcad-ui
# Sort menus alphabetically (mitcad#3260) on macOS, in the Qt frontend, the
# same scripts as tools/ui-sort-menus-test.sh in the Floating layout: off by
# default the configured order; turned on in Settings, the SOLID CREATE
# menu, the face's context menu (Solid and its More) and the browser's and
# the timeline's context menus (mitcad#3498, the body's Material filled as
# it opens) from A to Z across separators, a moved entry and a split
# button running their own commands; after a restart in Finnish still on and sorted by the
# translated labels; after another restart turned off, the configured order
# again. The navigation bar's Visual Style and View › Visual Style
# (mitcad#3635) with them, and in a fourth run in the Docked layout sorted
# after the preference is turned on and in their configured order again
# after it is turned off, in one window. The Settings window applies a change at once and has no OK: its
# own Cmd+W (Ctrl+W in Qt's terms) closes it where the dialog's Return does.
# Usage: tools/ui-macos-sort-menus-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-sort-menus}"
UI_TIMEOUT=300
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/panel-message-top.json" --save "$UI_OUT/files/part.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG

# run_script <script> [options…]: the shared script, its Preferences' Return
# a Ctrl+W, on part.mitcad in the Floating layout (the layout in $chrome
# when set) with the settings the runs share (MITCAD_SETTINGS_DIR of ui_init); its log kept as <script>.log.
run_script() {
  local script=$1 input
  shift
  input=$UI_OUT/$script.mitcad-ui
  sed 's/^key Return$/key Ctrl+W/' "$here/ui-scripts/$script.mitcad-ui" > "$input"
  MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=70 MITCAD_DEBUG_LOG_DIR=$UI_OUT/logs-$script \
    MITCAD_TEST_INPUT=$input \
    ui_run_app "$script" --ui=qt --no-recovery --no-mcp --chrome="${chrome:-floating}" "$@" --open "$UI_OUT/files/part.mitcad"
  ui_expect_log 'TestDriver: done' "the shared steps ran to their end ($script)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($script)"
  cp "$UI_LOG_FILE" "$UI_OUT/$script.log"
}

# check <mode> <arguments…>: the logged orders (sort-menus-check.py).
check() {
  if python3 -I "$here/ui-scripts/sort-menus-check.py" "$@"; then
    ui_pass "the menus' orders ($1)"
  else
    ui_fail "the menus' orders ($1)"
  fi
}

run_script sort-menus
ui_expect_log '^Preferences: sort menus on$' 'the preference turned on in Settings'
ui_expect_log '^Command Fillet started' 'Fillet from the sorted context menu'
ui_expect_log '^Material tool for bodies ' "Material's More… from the sorted browser menu"
ui_expect_log '^Marker at 1 of 2$' 'Roll Timeline Marker Here from the sorted timeline menu'
ui_expect_log '^Sketch tool 2-Point Rectangle$' "the Rectangles split button's own command"
check first "$UI_OUT/sort-menus.log"

run_script sort-menus-language --language=fi
check language "$UI_OUT/sort-menus-language.log" fi

run_script sort-menus-off
ui_expect_log '^Preferences: sort menus off$' 'the preference turned off in Settings'
check off "$UI_OUT/sort-menus-off.log" "$UI_OUT/sort-menus.log"
chrome=docked run_script sort-menus-styles
ui_expect_log '^Preferences: sort menus on$' 'the preference turned on again in Settings (Docked)'
check styles "$UI_OUT/sort-menus-styles.log"
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt sort menus'
