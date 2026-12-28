#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PreferencesRestore.cpp app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/framework/SettingsWindow.cpp app/framework/SettingsWindow.hpp app/framework/TestDriver.cpp
# check-all sources: app/framework/ChromeStyle.cpp app/browser/ActivateQuestion.cpp app/sketch/SketchPreferences.cpp
# check-all sources: app/agent/ChatSettings.cpp app/library/SupplierShops.cpp app/framework/RibbonLabels.cpp
# check-all sources: app/framework/DesignSwitch.cpp app/commands/JointNaming.cpp app/view/QuickSnapshot.cpp
# check-all sources: app/drawings/DrawingPreferences.cpp app/framework/AppSettings.cpp app/view/PreferencePages.cpp
# check-all sources: tools/ui-scripts/preferences-restore.mitcad-ui
# Preferences › Restore Defaults (mitcad#1887, GitHub mitcad/Mitcad#357)
# through the real UI, the shared input script
# tools/ui-scripts/preferences-restore.mitcad-ui (also run by
# tools/ui-windows-preferences-restore-test.ps1 and
# tools/ui-macos-preferences-restore-test.sh) on a new design: preferences
# changed on 3D View, Appearance, Browser and Timeline, General, Design,
# Sketch, Assembly, Drawings and Files and Saving (mitcad#6407: Toolbar
# labels, Ctrl+Tab switches, sketch angles' zeros, joints named after their
# type, drawing view previews and the Quick Snapshot format had no reset);
# Restore Defaults › Current Group on 3D View, confirmed, puts only 3D View
# back to its defaults (shown at once and saved, the other pages keep their
# changes); › All Settings, confirmed, puts every page back, while a recent
# file, a library source and a folder searched for missing files stay.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preferences-restore-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/preferences-restore.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'preferences restore driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# The orientation cube's size (mitcad#2071): 150 % at once, back on Cancel.
# Before the next dialog's OK, which sets the saved 100 % again itself.
awk '/^Orientation cube size 150 %$/ { on = 1 }
  /^Preferences: small circles full$/ { exit }
  on && /^Orientation cube size 100 %$/ { found = 1 }
  END { exit !found }' "$UI_LOG" || ui_fail 'Cancel did not put the orientation cube size back'
echo 'ok   Cancel put the orientation cube size back'
grep -q '^Preferences: orientation cube size ' "$UI_LOG" && ui_fail 'the cancelled cube size was saved'
ui_expect_log 'Preferences: small circles full' 'preferences changed on 3D View'
ui_expect_log 'Preferences: ghost inactive components off' 'and on Browser and Timeline'
ui_expect_log 'Preferences: click adds to the selection in sketches on' 'and on Sketch'
ui_expect_log 'Preferences restore defaults asked: Restore the defaults of the 3D View settings?' \
  'Current Group asks first, naming the page'
ui_expect_log 'Kept: recent files, library sources and fetched libraries, favorites, window sizes and places' \
  'the question says what is kept'
ui_expect_log 'Preferences: restore defaults, current group: view3d' '3D View back to its defaults'
ui_expect_log 'Preferences restore defaults asked: Restore the defaults of all settings?' 'All Settings asks first'
ui_expect_log 'Preferences: restore defaults, all settings: appearance, view3d, browser, graphics, general' \
  'every page back to its defaults'
ui_expect_log 'TestDriver: done' 'the pages show the defaults, the store holds them, a recent file and a library source stay'
ui_finish 'UI preferences restore defaults'
