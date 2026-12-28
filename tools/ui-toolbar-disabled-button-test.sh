#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/DisabledButtonMenu.hpp
# check-all sources: app/framework/TestDriverPointer.cpp tools/ui-scripts/toolbar-disabled-button.mitcad-ui
# A disabled toolbar button's right-click menu (mitcad#6386, GitHub #1862)
# through the real UI, the shared input script
# tools/ui-scripts/toolbar-disabled-button.mitcad-ui (also run by
# tools/ui-windows-toolbar-disabled-button-test.ps1), in the Floating and
# the Docked layout of an empty design: Revolve's own button, a pinned
# Sweep and the Pattern split button open the menu an enabled button has,
# Reset This Group in it, and Revolve's left click does nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-toolbar-disabled-button-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/toolbar-disabled-button.mitcad-ui
ui_start_display

# run_layout <floating|docked>: the shared script in that layout.
run_layout() {
  ui_start_app --ui=qt --no-mcp "--chrome=$1"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "disabled toolbar button driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "a disabled toolbar button's menu ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Toolbar disabled button'
