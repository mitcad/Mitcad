#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/home-menu.mitcad-ui
# The Home button's menu (mitcad#4119, MitCad Cloud report #1543) through
# the real UI, the input script tools/ui-scripts/home-menu.mitcad-ui on the
# demo block, in the Floating and the Docked layout: a right-click on the
# house beside the orientation cube opens the cube's menu (its entries
# logged, no menu of the view beneath), its Set Current View as Home saves
# the view, and after a turn a left-click on the house returns to it; Tab
# gives the house the keyboard and Shift+F10 opens the same menu; the
# cube's own right-click menu stays as it was.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-home-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The test's files stay in the git-ignored build folder.
work=$root/build/ui-home-menu${UI_PASS_SUFFIX-}
mkdir -p "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/home-menu.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== $chrome"
  ui_start_app --ui=qt --no-mcp --demo --chrome="$chrome"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: Home button menu driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: Home button menu driver failed"; exit 1; }
  ui_expect_log 'Home button menu: right-click' "$chrome: a right-click on the house opened the cube's menu"
  ui_expect_log 'Saved named view Home' "$chrome: Set Current View as Home from the house's menu"
  ui_expect_log 'Home button menu: keyboard' "$chrome: Shift+F10 on the house opened the menu"
  ui_expect_log 'TestDriver: done' "$chrome: the steps completed"
done
ui_finish 'UI Home button menu'
