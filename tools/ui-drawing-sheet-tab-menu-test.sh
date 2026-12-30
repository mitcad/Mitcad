#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/OcctViewer.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-sheet-tab-menu.mitcad-ui tools/ui-scripts/drawing-sheet-tab-menu.json
# Right clicks on the drawing bar's sheet tabs (mitcad#3644, GitHub
# mitcad/Mitcad#1247) through the real UI, the input script
# tools/ui-scripts/drawing-sheet-tab-menu.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-sheet-tab-menu.json: a drawing
# of fourteen sheets, whose tabs scroll in a 1024 px window), run in the
# Floating layout (Docked in this test's twin). A right click on the shown
# sheet's tab, twice, and on another sheet's tab opens that tab's menu
# alone, never the 3D view's menu behind the drawing; the tabs' scroll
# button and the drawing's name open none; a left click on a tab still
# shows its sheet; the drawing closed, the 3D view's own menu opens again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-tab-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sheet-tab-menu.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-tab-menu.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-tab-menu.json" --save "$work/tabs.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/tabs.mitcad" "$work/tabs-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/tabs-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet tab menu driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing sheet menu: sheet 1: Rename' "$layout: the shown sheet's tab opened its menu"
  ui_expect_log 'Drawing sheet menu: sheet 2: Rename' "$layout: another sheet's tab opened its menu"
  ui_expect_log 'Drawing sheet menu: none' "$layout: the scroll button opened no menu"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default there) in the Docked twin alone, Floating in
# the test's own run alone: neither uses anything of the other's (mitcad#7777).
if ui_layout_part docked; then
  run_layout docked
fi
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI drawing sheet tab menu'
