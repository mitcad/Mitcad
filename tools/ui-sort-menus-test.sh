#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MenuSort.cpp app/framework/MenuSort.hpp app/framework/Ribbon.cpp
# check-all sources: app/framework/Dialogs.cpp app/MainWindow.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/view/ViewController.cpp tools/ui-scripts/sort-menus.mitcad-ui
# check-all sources: tools/ui-scripts/sort-menus-language.mitcad-ui tools/ui-scripts/sort-menus-off.mitcad-ui
# check-all sources: tools/ui-scripts/sort-menus-check.py tools/ui-scripts/panel-message-top.json tools/cli
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserMaterialMenu.cpp
# check-all sources: app/view/NavigationBar.cpp tools/ui-scripts/sort-menus-styles.mitcad-ui
# check-all sources: app/framework/MenuBarReveal.cpp app/WindowManager.cpp
# Sort menus alphabetically (mitcad#3260, GitHub mitcad/Mitcad#1001) through
# the real UI, in the Floating layout (the fourth run Docked), on a cube
# that mitcad-cli makes, in four runs that share their settings:
#   1. sort-menus: off by default, the SOLID CREATE menu, the face's context
#      menu and the browser's and the timeline's context menus (mitcad#3498)
#      in their configured order; turned on in Preferences, all from A to Z
#      across separators, their submenus too (the face's
#      selection-dependent More, the body's Material that fills itself as
#      it opens), and an entry that moved still runs its own command
#      (Cylinder, Fillet, Material's More…, Roll Timeline Marker Here); in a
#      sketch the Rectangles split button's menu is sorted and the button
#      still starts 2-Point Rectangle; the navigation bar's Visual Style
#      and View › Visual Style (mitcad#3635) sorted across separators,
#      a moved style the check of both and the bar's tooltip; the ☰ menu,
#      its menus and their submenus, and the title row's File (mitcad#7914).
#   2. sort-menus-language, after a restart in Finnish: still on, the menus
#      sorted by their translated labels.
#   3. sort-menus-off, after another restart: Preferences shows it on;
#      turned off, the menus are in their configured order again, the two
#      Visual Style menus, sorted before, on their next opening.
#   4. sort-menus-styles, after another restart in the Docked layout: the
#      two Visual Style menus as configured, sorted after it is turned on
#      and as configured again after it is turned off, in one window; the ☰
#      menu, View and Tools › Libraries the same, also after a change of the
#      command layout (mitcad#7914).
# tools/ui-scripts/sort-menus-check.py reads the logged orders.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sort-menus-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sort-menus.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/part.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG
ui_start_display

# run_script <script> [options…]: one of the shared scripts on part.mitcad
# in the Floating layout (the layout in $chrome when set), with the
# settings the runs share, to the driver's end; its log kept as
# $work/<script>.log.
run_script() {
  local script=$1
  shift
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  export MITCAD_DEBUG_LOG_DIR=$work/logs-$script
  ui_start_app --ui=qt --no-mcp --chrome="${chrome:-floating}" "$@" --open "$work/part.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($script)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "MitCad failed ($script)"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "a failed driver step ($script)"; exit 1; }
  ui_expect_log 'TestDriver: done' "the steps ran to their end ($script)"
  cp "$UI_LOG" "$work/$script.log"
}

# check <mode> <arguments…>: the logged orders (sort-menus-check.py).
check() {
  python3 -I "$here/ui-scripts/sort-menus-check.py" "$@" || ui_fail "the menus' orders ($1)"
}

run_script sort-menus
ui_expect_log 'Preferences: sort menus on' 'the preference turned on in Preferences'
ui_expect_log 'Menu sorted SOLID/CREATE: ' 'the SOLID CREATE menu sorted as it opened'
ui_expect_log 'Menu sorted context menu: ' "the face's context menu shown sorted"
ui_expect_log 'Command Fillet started' "Fillet from the sorted context menu"
ui_expect_log 'Menu sorted browser menu: ' "the browser's context menu shown sorted"
ui_expect_log 'Material tool for bodies ' "Material's More… from the sorted browser menu"
ui_expect_log 'Menu sorted timeline menu: ' "the timeline's context menu shown sorted"
ui_expect_log 'Marker at 1 of 2' "Roll Timeline Marker Here from the sorted timeline menu"
ui_expect_log 'Sketch tool 2-Point Rectangle' "the Rectangles split button's own command"
ui_expect_log 'Menu sorted navigation bar Visual Style: ' "the navigation bar's Visual Style sorted"
ui_expect_log 'Menu sorted VIEW/VISUAL STYLE: ' 'View › Visual Style sorted'
check first "$work/sort-menus.log"

run_script sort-menus-language --language=fi
ui_expect_log 'Language: fi (--language)' 'the restart in Finnish'
check language "$work/sort-menus-language.log" fi

run_script sort-menus-off
ui_expect_log 'Preferences: sort menus off' 'the preference turned off in Preferences'
check off "$work/sort-menus-off.log" "$work/sort-menus.log"

if ui_layout_part docked; then
  chrome=docked run_script sort-menus-styles
  ui_expect_log 'Preferences: sort menus on' 'the preference turned on again (Docked)'
  ui_expect_log 'Menu sorted navigation bar Visual Style: ' "the bar's Visual Style sorted (Docked)"
  ui_expect_log 'Menu sorted VIEW/VISUAL STYLE: ' 'View › Visual Style sorted (Docked)'
  ui_expect_log 'Menu in configured order VIEW/VISUAL STYLE: ' 'View › Visual Style as configured again (Docked)'
  check styles "$work/sort-menus-styles.log"
fi
ui_finish 'UI sort menus'
