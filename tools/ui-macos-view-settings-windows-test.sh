#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp
# check-all sources: app/view/Navigation.hpp app/WindowManager.cpp app/framework/SettingsWindow.cpp
# check-all sources: tools/ui-scripts/view-settings-windows.mitcad-ui
# check-all sources: tools/ui-scripts/view-settings-windows-restored.mitcad-ui
# The view settings with two designs open (mitcad#4454, mitcad#4472) in the
# macOS VM through the Qt frontend, as tools/ui-view-settings-windows-test.sh
# does on Linux: two runs, Floating, that share their settings (the
# MITCAD_SETTINGS_DIR of ui_init, kept between them):
#   1. tools/ui-scripts/view-settings-windows.mitcad-ui on the demo block
#      and a new design: the navigation preset CA chosen in the Settings
#      window from the new design works at once in the demo block's design,
#      and its View menu's visual style and grid, saved after it, leave the
#      saved navigation as it was.
#   2. tools/ui-scripts/view-settings-windows-restored.mitcad-ui after the
#      restart: CA is read back (not the macOS default Trackpad, the
#      reported case) and navigates the view, with the first run's visual
#      style and grid.
# The Settings window is a window of its own on macOS: it saves each change
# at once and has no OK or Cancel, so Return and Esc leave it open. The
# scripts' one "key Return" (OK of the Linux and Windows dialog) and
# "key Escape" (its Cancel) close it by its own Cmd+W (Ctrl+W in Qt's
# terms) instead; every check of the scripts stays. Between and after the
# runs the settings file itself is read, so that a Trackpad written back on
# the restart cannot hide behind the live view.
# Usage: tools/ui-macos-view-settings-windows-test.sh <app> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo "usage: $0 <app> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=180
export MITCAD_TEST_STEP_MS=100

# adapt from to source target: the shared script with its one "key <from>"
# line closing the Settings window by Cmd+W.
adapt() {
  local count
  count=$(grep -c "^key $1\$" "$2")
  if [ "$count" != 1 ]; then
    echo "$(basename "$2") has $count \"key $1\" lines, not the one that closes Preferences" >&2
    exit 1
  fi
  sed "s/^key $1\$/key Ctrl+W/" "$2" > "$3"
}

# saved_view key: the value of [view] <key> in the run's settings file(s).
saved_view() {
  find "$MITCAD_SETTINGS_DIR" -name '*.ini' -exec awk -v key="$1" '
    /^\[/ { section = $0; next }
    section == "[view]" && index($0, key "=") == 1 { print substr($0, length(key) + 2) }' {} +
}

# expect_saved_navigation when: the settings file holds CA and its scheme.
expect_saved_navigation() {
  local preset scheme
  preset=$(saved_view navigationPreset | tail -n 1)
  scheme=$(saved_view navigationScheme | tail -n 1)
  if [ "$preset" = ca ] && [ "$scheme" = middle-right-tap-zoom ]; then
    ui_pass "$1: the settings file holds the preset CA (middle-right-tap-zoom)"
  else
    ui_fail "$1: the settings file holds the preset '${preset:-none}', scheme '${scheme:-none}', not CA"
  fi
}

windows_script=$UI_OUT/view-settings-windows.mitcad-ui
restored_script=$UI_OUT/view-settings-windows-restored.mitcad-ui
adapt Return "$here/ui-scripts/view-settings-windows.mitcad-ui" "$windows_script"
adapt Escape "$here/ui-scripts/view-settings-windows-restored.mitcad-ui" "$restored_script"

echo '--- windows: CA chosen in the Settings window of one design'
MITCAD_TEST_INPUT=$windows_script \
  ui_run_app view-settings-windows --ui=qt --no-recovery --no-mcp --chrome=floating --demo
ui_expect_log '^Preferences: navigation preset CA$' 'CA chosen in the Settings window'
ui_expect_log 'View settings shared with 1 other window\(s\)' \
  "the navigation chosen in one design's Settings reached the other design"
ui_expect_log 'Middle and right navigation: a middle drag panned, middle \+ right orbited, a drag after a right tap came closer going up and went away going down, no context menu' \
  'CA navigates the other design at once'
ui_expect_log '^TestDriver: done' 'windows: the script ran to its end'
ui_expect_no_log 'TestDriver: FAIL' 'windows: no failed driver assertion'
expect_saved_navigation 'before the restart'
[ "$UI_FAILURES" = 0 ] || exit 1

echo '--- restored: the same settings after a restart'
MITCAD_TEST_INPUT=$restored_script \
  ui_run_app view-settings-windows-restored --ui=qt --no-recovery --no-mcp --chrome=floating
ui_expect_log 'Navigation controls: preset CA restored' 'CA is chosen after the restart, not the default Trackpad'
ui_expect_log '^TestDriver: done' 'restored: the script ran to its end'
ui_expect_no_log 'TestDriver: FAIL' 'restored: no failed driver assertion'
expect_saved_navigation 'after the restart'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt: view settings shared between design windows and kept over a restart'
