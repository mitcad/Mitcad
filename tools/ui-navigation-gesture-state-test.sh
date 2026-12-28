#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/Navigation.hpp app/view/ViewNavigation.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverNavigation.cpp app/framework/GlassCard.cpp
# check-all sources: tools/ui-scripts/navigation-gesture-state.mitcad-ui
# check-all sources: app/framework/MenuBarReveal.cpp app/framework/MenuBarReveal.hpp
# check-all sources: app/platform/PrecisionTouchpad.hpp app/platform/PrecisionTouchpadReports.hpp
# check-all sources: app/view/LeftRightChord.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp
# A press on the 3D view stays what it began as until its button is up
# (mitcad#1571, #1572, #1573) through the real UI, the shared input script
# tools/ui-scripts/navigation-gesture-state.mitcad-ui (also run by
# tools/ui-windows-navigation-gesture-state-test.ps1 and
# tools/ui-macos-navigation-test.sh) on the demo block, in the Floating and
# the Docked layout: keys pressed or released during a press keep its
# gesture and its click, a trackpad scroll while a button is held leaves
# the press a click, a scroll's end lets its button up at once, and the
# window deactivated during a drag ends it, as does F4 released elsewhere.
# With every button up, the Move without a click scheme's keys pan, orbit
# and zoom by pointer moves without a jump (mitcad#2784); Alt released
# after such a gesture opens no menu, Alt alone and Alt+F still open the
# ☰ menu and File (mitcad#2985). Three fingers slid orbit only where the
# navigation's Three-finger scroll row says so (mitcad#3398), and so does a
# Windows precision touchpad's slide decoded from synthesized contact
# reports (mitcad#3624). The left and the right button held together orbit,
# pan or zoom as a Custom table's Left + right drag row says, without a
# pick or a menu, in either press and release order (mitcad#3864).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-navigation-gesture-state-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/navigation-gesture-state.mitcad-ui
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== $chrome"
  ui_start_app --ui=qt --no-mcp --demo --chrome="$chrome"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: navigation gesture state driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: navigation gesture state driver failed"; exit 1; }
  ui_expect_log 'Navigation gesture state: keys changed during a press kept its gesture and its click' \
    "$chrome: keys changed during a press"
  ui_expect_log 'Navigation gesture state: a scroll with a button held' "$chrome: scrolls during a press"
  ui_expect_log 'Navigation gesture state: a deactivated window ended F4, Option and scroll drags' \
    "$chrome: the window deactivated during a drag"
  ui_expect_log 'Pointer move navigation: Shift panned, Alt orbited' \
    "$chrome: pan, orbit and zoom by pointer moves with every button up (mitcad#2784)"
  ui_expect_log 'Pointer move navigation: Alt released after an Alt gesture opened no menu' \
    "$chrome: Alt used by a pointer move opens no menu, Alt alone and Alt+F open theirs (mitcad#2985)"
  ui_expect_log 'Three-finger navigation: unassigned it left the camera; bound to Orbit it orbited' \
    "$chrome: a three-finger slide orbits only where its row says so (mitcad#3398)"
  ui_expect_log 'Touchpad three-finger navigation: decoded reports orbited with Orbit bound' \
    "$chrome: a touchpad's decoded three-finger slide orbits only where its row says so (mitcad#3624)"
  ui_expect_log 'Left and right navigation: either press and release order orbited without a pick or a menu' \
    "$chrome: the left and the right button together orbit, pan and zoom where their row says so (mitcad#3864)"
  ui_expect_log 'Pointer move navigation in a sketch tool: Alt or Shift moved nothing; Alt chosen: Shift panned' \
    "$chrome: the key left free by Pause alignment hints with navigates while a sketch tool runs (mitcad#4771)"
  ui_expect_log 'TestDriver: done' "$chrome: Ctrl released before a moved click, and F4 released elsewhere"
done
ui_finish 'UI navigation gesture state'
