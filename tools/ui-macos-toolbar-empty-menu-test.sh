#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriverPointer.cpp tools/ui-scripts/toolbar-empty-menu.mitcad-ui
# A right-click on an empty part of the toolbar panel (mitcad#5007) on
# macOS, through the test driver (tools/ui-scripts/toolbar-empty-menu.mitcad-ui,
# the same script as the Linux and Windows tests'), in the Floating and the
# Docked layout: the tab row's free room and an empty spot of the page open
# the tabs' menu of the tab shown, in the Docked layout followed by the
# window's panels.
# Usage: tools/ui-macos-toolbar-empty-menu-test.sh <app> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <app> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${2:-ui-macos-toolbar-empty-menu}"
UI_TIMEOUT=180
for layout in floating docked; do
  MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/toolbar-empty-menu.mitcad-ui \
    ui_run_app "toolbar-empty-menu-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout"
  ui_expect_log '^Ribbon empty part right-clicked at ' "a right-click on an empty part of the toolbar panel ($layout)"
  if [ "$layout" = docked ]; then
    ui_expect_log '^Ribbon panel menu SOLID: .*Reset Toolbar \| - \| Browser \| Timeline' \
      "docked: the tabs' menu, then the window's panels"
  else
    ui_expect_log '^Ribbon panel menu SOLID: .*Reset Toolbar$' "floating: the tabs' menu alone"
    ui_expect_no_log 'Reset Toolbar | - | Browser' "floating: no panels after the tabs' menu"
  fi
  ui_expect_log 'TestDriver: done' "the toolbar panel's empty parts ($layout)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
