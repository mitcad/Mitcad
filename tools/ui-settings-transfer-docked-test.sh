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
# cycle through starts of MitCad (mitcad#3436, follow-up of mitcad#3258),
# with the input scripts tools/ui-scripts/settings-transfer-docked-*.mitcad-ui:
#   1. export (the source profile, Docked): the Browser and the Command
#      panel at the right (the Browser above), the Timeline closed, the
#      Projects panel shown, Revolve's toolbar button removed; Export
#      Settings with the default groups. The file carries the panels by
#      side, place and visibility, the Projects choice and the toolbar
#      customization. A copy without the panels and the Projects choice
#      stands for a file of an older version.
#   2. import (a fresh destination profile, Docked): Import Settings of the
#      file; the toolbar customization at once, the panels marked for the
#      next start and not kept over at quit.
#   3. restart: the first window takes the imported arrangement; the
#      panels' sides, order and visibility, the Projects panel and the
#      toolbar match the source; the arrangement kept at quit is the
#      file's, panel by panel.
#   4. floating: the Projects panel shown in the Floating layout too.
#   5. older: the destination's own change (the Timeline at the left), then
#      Import Settings of the older file: nothing marked, the arrangement
#      kept at quit, the Projects choice kept.
#   6. older-check: the next start restores this computer's arrangement,
#      the Projects panel shown.
# The same steps run on Windows (tools/ui-windows-settings-transfer-docked-test.ps1)
# and macOS (tools/ui-macos-settings-transfer-docked-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-settings-transfer-docked-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-settings-transfer-docked.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
file=$work/docked.mitcad-settings
older=$work/older.mitcad-settings

# run name script chrome: one start of MitCad in the layout running
# tools/ui-scripts/settings-transfer-docked-<script>.mitcad-ui; the app
# ends with it.
run() {
  local name=$1
  echo "--- $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/settings-transfer-docked-$2.mitcad-ui
  "$UI_APP" --no-recovery --ui=qt --no-mcp "--chrome=$3" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the settings transfer driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the settings transfer driver failed: $(grep -E 'TestDriver|Dock |Preferences' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name"
  grep -E '^Dock state|^Dock layout|^Projects panel at the start' "$UI_LOG" | sed 's/^/     /'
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

ui_start_display

run "1. source: panels moved, closed and shown, a toolbar button removed, exported" export docked
[ -f "$file" ] || ui_fail "1. the settings file was not written"
source_layout=$(dock_layout "$file")
echo "$source_layout" | sed 's/^/     file: /'
grep -qx 'panel browserDock right true' <<< "$source_layout" || ui_fail "1. the file does not carry the Browser shown at the right"
grep -qx 'panel timelineDock bottom false' <<< "$source_layout" || ui_fail "1. the file does not carry the Timeline hidden"
grep -qx 'panel projectsDock left true' <<< "$source_layout" || ui_fail "1. the file does not carry the Projects panel shown"
grep -qx 'place right 0 browserDock' <<< "$source_layout" && grep -qx 'place right 1 commandDock' <<< "$source_layout" ||
  ui_fail "1. the file does not carry the Browser above the Command panel at the right"
[ "$(ini_value "$file" projects panelTopBar)" = true ] || ui_fail "1. the file does not carry the Projects panel's choice"
[ "$(ini_value "$file" view timelineHidden)" = true ] || ui_fail "1. the file does not carry the Timeline's choice (hidden)"
grep -q 'solid\.revolve' "$file" || ui_fail "1. the file does not carry the toolbar customization"
grep -q '^\[dockState\]' "$file" && ui_fail "1. the file carries the kept Qt arrangement (dockState)"
echo "ok   1. the file carries the panels by side, place and visibility, the Projects choice and the toolbar"

# A file of an older version: no Docked panels, no Projects choice of the
# top bar's layouts, no Timeline choice (mitcad#3663); the layout group
# still listed.
awk '/^\[/ { section = $0 }
  section != "[dockLayout]" && !(section == "[projects]" && /^panelTopBar=/) && !(section == "[view]" && /^timelineHidden=/)' \
  "$file" > "$older"
grep -q '^groups=.*layout' "$older" || ui_fail "the older file does not list the layout group"
grep -qE '^\[dockLayout\]|^panelTopBar=|^timelineHidden=' "$older" && ui_fail "the older file still has the new entries"

# A fresh profile for the destination.
export XDG_CONFIG_HOME=$work/destination
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
DEST_CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
[ -e "$DEST_CONF" ] && ui_fail "the destination profile is not fresh"

run "2. destination: a fresh profile imports the file" import docked
ui_expect_log 'Dock state not saved: the imported arrangement waits for the next start' \
  "2. the window's arrangement not kept over the imported one"
[ "$(ini_value "$DEST_CONF" dockState imported)" = true ] || ui_fail "2. the import did not mark the arrangement for the next start"
[ "$(ini_value "$DEST_CONF" projects panelTopBar)" = true ] || ui_fail "2. the Projects choice was not imported"

run "3. restart: the imported arrangement" restart docked
ui_expect_log 'Dock state saved: ' "3. the arrangement kept when MitCad ends"
[ -z "$(ini_value "$DEST_CONF" dockState imported)" ] || ui_fail "3. the imported mark is still set after the restart"
dest_layout=$(dock_layout "$DEST_CONF")
if [ "$dest_layout" != "$source_layout" ]; then
  echo "     file:"
  echo "$source_layout" | sed 's/^/       /'
  echo "     destination:"
  echo "$dest_layout" | sed 's/^/       /'
  ui_fail "3. the destination's panels differ from the source's"
fi
echo "ok   3. the destination's panels match the source's: sides, order and visibility"

run "4. Floating: the Projects panel's choice of both layouts" floating floating

run "5. the destination's own change, then an older file imported" older docked
ui_expect_log 'Dock state saved: ' "5. the window's arrangement kept when MitCad ends"
grep -q '^Dock state not saved' "$UI_LOG" && ui_fail "5. the older file marked an arrangement for the next start"
[ -z "$(ini_value "$DEST_CONF" dockState imported)" ] || ui_fail "5. the older file marked an arrangement for the next start"
[ "$(ini_value "$DEST_CONF" projects panelTopBar)" = true ] || ui_fail "5. the older file took the Projects choice back to its default"
echo "ok   5. nothing marked, the Projects choice kept"

run "6. the destination's arrangement and Projects choice as they were" older-check docked

ui_finish 'UI settings transfer of the Docked layout'
