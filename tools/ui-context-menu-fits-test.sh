#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowContextMenu.cpp app/MainWindow.cpp app/browser app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-scripts/context-menu-fits.mitcad-ui
# check-all sources: tools/ui-scripts/context-menu-fits.json tools/ui-scripts/context-menu-fits-bracket.json
# Context menus in one column inside the screen (mitcad#5601;
# docs/ui-conventions.md, "Context menus") through the real UI: the shared
# steps tools/ui-scripts/context-menu-fits.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/context-menu-fits.json, with
# Bracket.mitcad from tools/ui-scripts/context-menu-fits-bracket.json
# linked beside it), in a 1280 x 800 window on a 1920 x 1080 screen, in
# the Floating and the Docked layout. The Browser's menu of a component,
# of a linked component (mitcad#5640) and the view's menu on a body each
# open in one column inside the screen (the test driver's
# expect-popup-fits): before mitcad#5601 the body's menu, with its 13
# analyses as entries of its own, was taller than the screen, and Qt
# wrapped it into a second column; before mitcad#5640 the linked
# component's menu had its own 6 entries (up to 7) at its top level.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-context-menu-fits-test.sh
set -uo pipefail
export UI_SCREEN_WIDTH=1920 UI_SCREEN_HEIGHT=1080
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-context-menu-fits.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/context-menu-fits.mitcad-ui
"$cli" run "$here/ui-scripts/context-menu-fits-bracket.json" --save "$work/Bracket.mitcad" || exit 1
(cd "$work" && "$cli" run "$here/ui-scripts/context-menu-fits.json" --save "$work/menus.mitcad") || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout"
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/menus.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "context menus ($layout): the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { ui_fail "context menus ($layout): the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "the component's, the linked component's and the body's menus in one column inside the screen ($layout)"
  grep -F 'TestDriver: popup fits: ' "$UI_LOG"
  UI_RUNNER=""
done
ui_finish 'UI context menus in one column inside the screen'
