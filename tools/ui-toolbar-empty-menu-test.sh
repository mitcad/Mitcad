#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriverPointer.cpp tools/ui-scripts/toolbar-empty-menu.mitcad-ui
# A right-click on an empty part of the toolbar panel (mitcad#5007, GitHub
# #1652) through the real UI, the shared input script
# tools/ui-scripts/toolbar-empty-menu.mitcad-ui (also run by
# tools/ui-windows-toolbar-empty-menu-test.ps1 and
# tools/ui-macos-toolbar-empty-menu-test.sh), in the Floating and the Docked
# layout: the tab row's free room and an empty spot of the page open the
# tabs' menu of the tab shown, in the Docked layout followed by the
# window's panels; a tab's right-click keeps the tabs' menu alone.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-toolbar-empty-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/toolbar-empty-menu.mitcad-ui
ui_start_display

# run_layout <floating|docked>: the shared script in that layout.
run_layout() {
  ui_start_app --ui=qt --no-mcp "--chrome=$1"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "toolbar empty-part menu driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the toolbar panel's empty parts ($1)"
  ui_expect_log 'Ribbon empty part right-clicked at ' "a right-click on an empty part of the toolbar panel ($1)"
  local panels
  panels=$(grep -cE '^Ribbon panel menu SOLID: .*Reset Toolbar \| - \| Browser \| Timeline( \| |$)' "$UI_LOG")
  local alone
  alone=$(grep -cE '^Ribbon panel menu SOLID: .*Reset Toolbar$' "$UI_LOG")
  if [ "$1" = docked ]; then
    if [ "$panels" -eq 2 ] && [ "$alone" -eq 0 ]; then
      echo "ok   docked: the tabs' menu, then the window's panels, from the tab row and the page"
    else
      grep -E '^Ribbon panel menu ' "$UI_LOG" >&2
      ui_fail "docked: the tabs' menu of the empty parts lacks the window's panels"
    fi
  else
    if [ "$alone" -eq 2 ] && [ "$panels" -eq 0 ]; then
      echo "ok   floating: the tabs' menu alone, from the tab row and the page"
    else
      grep -E '^Ribbon panel menu ' "$UI_LOG" >&2
      ui_fail "floating: the tabs' menu of the empty parts is not the tabs' entries alone"
    fi
  fi
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Toolbar empty-part menu'
