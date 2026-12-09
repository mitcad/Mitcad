#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowDocks.cpp app/framework/DockLayoutTransfer.cpp app/framework/DockLayoutTransfer.hpp
# check-all sources: app/framework/SettingsTransfer.cpp app/framework/SettingsTransfer.hpp app/view/PreferencesTransfer.cpp
# check-all sources: app/framework/DockState.cpp app/framework/DockState.hpp app/WindowManager.cpp app/MainWindow.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp app/framework/AppSettings.cpp
# check-all sources: app/framework/CommandLayout.cpp app/framework/Ribbon.cpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverDocks.cpp
# check-all sources: tools/ui-scripts/settings-transfer-docked-export.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-import.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-restart.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-floating.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-older.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-older-check.mitcad-ui
# Export and Import Settings with the Docked layout's panels, the whole
# cycle through starts of MitCad (mitcad#3436, follow-up of mitcad#3258) on
# macOS, in the Qt frontend, the shared input scripts of
# tools/ui-settings-transfer-docked-test.sh (Linux) and
# tools/ui-windows-settings-transfer-docked-test.ps1 (Windows):
#   1. export (the source profile, Docked): the Browser and the Command
#      panel at the right (the Browser above), the Timeline closed, the
#      Projects panel shown, Revolve's toolbar button removed; Export
#      Settings with the default groups. A copy without the panels and the
#      Projects choice stands for a file of an older version.
#   2. import (a fresh destination profile, Docked): Import Settings of the
#      file; the panels marked for the next start and not kept over at quit.
#   3. restart: the imported arrangement, the Projects panel and the
#      toolbar as in the source; the arrangement kept at quit is the
#      file's, panel by panel.
#   4. floating: the Projects panel shown in the Floating layout too.
#   5. older: the destination's own change, then Import Settings of the
#      older file: nothing marked, the Projects choice kept.
#   6. older-check: the next start restores this computer's arrangement.
# Usage: tools/ui-macos-settings-transfer-docked-test.sh <app> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo "usage: $0 <app> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$2"
ui_fixture_documents
UI_TIMEOUT=240
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
file=$MITCAD_TEST_WORK/docked.mitcad-settings
older=$MITCAD_TEST_WORK/older.mitcad-settings
[ ! -e "$file" ] || mv -f "$file" "$file.previous"
[ ! -e "$older" ] || mv -f "$older" "$older.previous"
runs=0

# run description script chrome: one start of MitCad in the layout running
# tools/ui-scripts/settings-transfer-docked-<script>.mitcad-ui; the app
# ends with it.
run() {
  runs=$((runs + 1))
  echo "--- $1"
  MITCAD_TEST_INPUT=$here/ui-scripts/settings-transfer-docked-$2.mitcad-ui \
    ui_run_app "settings-transfer-docked-$runs-$2" --ui=qt --no-native-dialogs --no-recovery --no-mcp "--chrome=$3"
  ui_expect_log '^TestDriver: done' "$1"
  ui_expect_no_log 'TestDriver: FAIL' "$1: no failed assertion"
  grep -E '^Dock state|^Dock layout|^Projects panel at the start' "$UI_LOG_FILE" | sed 's/^/     /'
  [ "$UI_FAILURES" = 0 ] || exit 1
}

check() {
  if eval "$1"; then ui_pass "$2"; else ui_fail "$2"; exit 1; fi
}

# The settings file of the runs (an INI file under MITCAD_SETTINGS_DIR).
settings_file() {
  find "$MITCAD_SETTINGS_DIR" -name '*.ini' | head -n 1
}

# dock_layout file: the Docked panels' arrangement an INI file holds
# (dockLayout/<panel>/area, position, shown): a line "panel <name> <side>
# <shown>" for each panel and "place <side> <rank> <name>" for each shown
# one, ranked in its side's order.
dock_layout() {
  awk '
    /^\[/ { inside = ($0 == "[dockLayout]"); next }
    inside && index($0, "=") > 0 {
      eq = index($0, "=")
      key = substr($0, 1, eq - 1)
      sep = index(key, "\\")
      if (sep == 0) next
      dock = substr(key, 1, sep - 1)
      value[dock, substr(key, sep + 1)] = substr($0, eq + 1)
      docks[dock] = 1
    }
    END {
      for (d in docks) {
        print "panel " d " " value[d, "area"] " " value[d, "shown"]
        if (value[d, "shown"] == "true") printf "place %s %04d %s\n", value[d, "area"], value[d, "position"], d
      }
    }' "$1" | LC_ALL=C sort |
    awk '$1 == "place" { if ($2 != side) { side = $2; rank = 0 } print "place " $2 " " rank++ " " $4; next } { print }'
}

# ini_value file section key: the value of key in [section] of an INI file.
ini_value() {
  awk -v section="[$2]" -v key="$3" '
    /^\[/ { inside = ($0 == section); next }
    inside && index($0, key "=") == 1 { print substr($0, length(key) + 2); exit }' "$1"
}

run "1. source: panels moved, closed and shown, a toolbar button removed, exported" export docked
check '[ -f "$file" ]' "1. the settings file written"
source_layout=$(dock_layout "$file")
echo "$source_layout" | sed 's/^/     file: /'
check 'grep -qx "panel browserDock right true" <<< "$source_layout"' "1. the file carries the Browser shown at the right"
check 'grep -qx "panel timelineDock bottom false" <<< "$source_layout"' "1. the file carries the Timeline hidden"
check 'grep -qx "panel projectsDock left true" <<< "$source_layout"' "1. the file carries the Projects panel shown"
check 'grep -qx "place right 0 browserDock" <<< "$source_layout" && grep -qx "place right 1 commandDock" <<< "$source_layout"' \
  "1. the file carries the Browser above the Command panel at the right"
check '[ "$(ini_value "$file" projects panelTopBar)" = true ]' "1. the file carries the Projects panel's choice"
check '[ "$(ini_value "$file" view timelineHidden)" = true ]' "1. the file carries the Timeline's choice (hidden)"
check 'grep -q "solid\.revolve" "$file"' "1. the file carries the toolbar customization"
check '! grep -q "^\[dockState\]" "$file"' "1. the file has no kept Qt arrangement (dockState)"

# A file of an older version: no Docked panels, no Projects choice of the
# top bar's layouts, no Timeline choice (mitcad#3663); the layout group
# still listed.
awk '/^\[/ { section = $0 }
  section != "[dockLayout]" && !(section == "[projects]" && /^panelTopBar=/) && !(section == "[view]" && /^timelineHidden=/)' \
  "$file" > "$older"
check 'grep -q "^groups=.*layout" "$older"' "the older file lists the layout group"
check '! grep -qE "^\[dockLayout\]|^panelTopBar=|^timelineHidden=" "$older"' "the older file has none of the new entries"

# A fresh profile for the destination.
export MITCAD_SETTINGS_DIR=$UI_ROOT/settings-destination
mkdir -p "$MITCAD_SETTINGS_DIR"
check '[ -z "$(settings_file)" ]' "the destination profile is fresh"

run "2. destination: a fresh profile imports the file" import docked
ui_expect_log '^Dock state not saved: the imported arrangement waits for the next start' \
  "2. the window's arrangement not kept over the imported one"
dest=$(settings_file)
check '[ -n "$dest" ] && [ "$(ini_value "$dest" dockState imported)" = true ]' "2. the arrangement marked for the next start"
check '[ "$(ini_value "$dest" projects panelTopBar)" = true ]' "2. the Projects choice imported"

run "3. restart: the imported arrangement" restart docked
ui_expect_log '^Dock state saved: ' "3. the arrangement kept when MitCad ends"
check '[ -z "$(ini_value "$dest" dockState imported)" ]' "3. the imported mark gone after the restart"
dest_layout=$(dock_layout "$dest")
if [ "$dest_layout" != "$source_layout" ]; then
  echo "     destination:"
  echo "$dest_layout" | sed 's/^/       /'
fi
check '[ "$dest_layout" = "$source_layout" ]' "3. the destination's panels match the source's: sides, order and visibility"

run "4. Floating: the Projects panel's choice of both layouts" floating floating

run "5. the destination's own change, then an older file imported" older docked
ui_expect_log '^Dock state saved: ' "5. the window's arrangement kept when MitCad ends"
check '! grep -q "^Dock state not saved" "$UI_LOG_FILE"' "5. nothing marked by the older file"
check '[ -z "$(ini_value "$dest" dockState imported)" ]' "5. no imported mark after the older file"
check '[ "$(ini_value "$dest" projects panelTopBar)" = true ]' "5. the Projects choice kept"

run "6. the destination's arrangement and Projects choice as they were" older-check docked

[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt: Export and Import Settings with the Docked layout'"'"'s panels'
