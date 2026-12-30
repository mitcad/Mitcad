#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowPanelLayouts.cpp app/framework/PanelLayouts.cpp app/framework/PanelLayouts.hpp
# check-all sources: app/framework/DesignTags.cpp app/framework/DesignTags.hpp app/view/PanelLayoutsPreference.cpp
# check-all sources: app/MainWindowDocks.cpp app/framework/DockState.cpp app/framework/DockState.hpp
# check-all sources: app/WindowManager.cpp app/DocumentFrame.cpp app/ViewerVisibility.cpp app/framework/WindowStyle.cpp
# check-all sources: app/view/ViewController.cpp app/MainWindow.cpp tools/cli
# check-all sources: app/browser/ParametersDialog.cpp app/browser/BrowserController.cpp
# check-all sources: tools/ui-scripts/panel-layouts-capture.mitcad-ui tools/ui-scripts/panel-layouts-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/panel-layouts-screen-gone.mitcad-ui tools/ui-scripts/panel-layouts-windows.mitcad-ui
# check-all sources: tools/ui-scripts/panel-layouts-new-design.mitcad-ui tools/ui-scripts/panel-layouts-save-as.mitcad-ui
# Captured Docked panel layouts reused across designs, and the designs'
# tag colors (mitcad#3634, GitHub mitcad/Mitcad#1232), through starts of
# MitCad with the input scripts tools/ui-scripts/panel-layouts-*.mitcad-ui:
#   1. capture: Preferences › Display › Panel layouts captures the
#      floating Browser twice, renames, moves, chooses and clears the
#      default, removes, applies; a second design opens with the default,
#      each tab with its own color and its own floating panels; first's tab
#      color chosen and its arrangement changed: kept when MitCad ends.
#   2. reopen: first.mitcad opens with its own arrangement and color;
#      given the default again, its own is forgotten when MitCad ends.
#   3. screen-gone: the default capture's floating Browser on a screen no
#      longer connected: docked, the log names it.
#   4. windows: designs in separate windows, their floating Browsers at
#      one place: the active design's takes precedence.
#   5. new-design: no panel layout captured (the settings emptied), the
#      Browser and the Command panel floated; File › New Design beside
#      first.mitcad: both floating and shown at the same places in the new
#      tab, each tab showing its own design's (mitcad#3900, GitHub
#      mitcad/Mitcad#1351).
#   6. save-as: no panel layout captured, the Browser floated; Save As
#      renamed.mitcad: the floating Browser's title row names renamed at
#      once, as the tab does; a new design's first save names it too
#      (mitcad#4330). The floated Browser, Command and Timeline keep their
#      panel names as their system titles (mitcad#4502). The Parameters
#      window is titled "Parameters" and shows its design's dot and name in
#      a row, which follows Save As and Tab Color while open; the new
#      design's own one names it (mitcad#5185, mitcad#6769).
# What one Xvfb screen cannot show (floating panels on a second monitor,
# a monitor unplugged while MitCad runs, a window manager's tiling) is in
# docs/floating-panels-checklist.md.
#
# Runs headless on Xvfb (see ui-test-lib.sh). MitCad is started here, not
# with ui_start_app, which moves the window to the screen's corner once it
# shows; the window's place is kept between the starts.
# Usage: tools/ui-panel-layouts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
ui_layout_only docked "captured Docked panel layouts"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-panel-layouts.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf

# Two synthetic designs.
fixture() {
  local name=$1 length=$2 width=$3 height=$4
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0], "length": %s, "width": %s, "height": %s, "operation": "new_body"}}]\n' \
    "$length" "$width" "$height" > "$work/$name.json"
  "$cli" run "$work/$name.json" --save "$work/$name.mitcad" > "$work/cli-$name.log" 2>&1 ||
    { cat "$work/cli-$name.log"; ui_fail "mitcad-cli $name"; exit 1; }
}

# run name script [app options]: one Docked start of MitCad running
# tools/ui-scripts/panel-layouts-<script>.mitcad-ui; the app ends with it.
run() {
  local name=$1
  echo "--- $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/panel-layouts-$2.mitcad-ui
  shift 2
  "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome=docked "$@" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the panel layouts driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the panel layouts driver failed: $(grep -E 'TestDriver|Panel layout|Design panel|Floating panels' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name"
  grep -E '^(Panel layout|Design panel layout|Design tab color|Document tab colors|Floating panels)' "$UI_LOG" |
    sed 's/^/     /'
}

# expect_line regex description: a line of the ended app's log.
expect_line() {
  if grep -Eq -- "$1" "$UI_LOG"; then echo "ok   $2"; else ui_fail "$2: '$1' not in the log"; fi
}

ui_start_display
fixture first 10 20 30
fixture second 4 5 6
rm -f "$CONF"
mkdir -p "$(dirname "$CONF")"

run "1. captured, applied, a second design, first changed" capture --open "$work/first.mitcad"
expect_line '^Design panel layout kept: first[.]mitcad: .*browserDock right' "1. first.mitcad keeps its own arrangement"
expect_line "^Design panel layout: second[.]mitcad as the default 'Floating Browser'$" \
  "1. second.mitcad keeps none, being the default's"
grep -q '^\[panelLayouts\]' "$CONF" || ui_fail "1. no [panelLayouts] in $CONF"
grep -q '^\[designPanelLayouts\]' "$CONF" || ui_fail "1. no [designPanelLayouts] in $CONF"
grep -q '^\[designTabColors\]' "$CONF" || ui_fail "1. no [designTabColors] in $CONF"
echo "ok   1. the captures, first's arrangement and color kept in the settings"

run "2. first's own arrangement, then the default again" reopen --open "$work/first.mitcad"
expect_line "^Design panel layout: first[.]mitcad as the default 'Floating Browser', its own forgotten$" \
  "2. first.mitcad's own arrangement forgotten"
if grep -qE '^[0-9a-f]+.(state|shapes)=' <(sed -n '/^\[designPanelLayouts\]/,/^\[/p' "$CONF"); then
  ui_fail "2. a design's own arrangement is still kept"
fi
echo "ok   2. no design keeps an arrangement of its own"

grep -qE '^[0-9a-f]+.floating.browserDock.screen=' "$CONF" ||
  ui_fail "3. the default capture's floating Browser keeps no screen"
# The settings as they are, for the next start: the screen given back.
cp "$CONF" "$work/settings-before-screen-gone.conf"
sed -i 's/^\([0-9a-f]\+.floating.browserDock.screen=\).*/\1gone-monitor/' "$CONF"
grep -qE '^[0-9a-f]+.floating.browserDock.screen=gone-monitor$' "$CONF" || ui_fail "3. the kept screen was not renamed"
run "3. the capture's screen gone: the Browser docked" screen-gone
cp "$work/settings-before-screen-gone.conf" "$CONF"

run "4. separate windows: the active design's floating panels first" windows --open "$work/first.mitcad"

# No default capture, nothing kept: the Docked layout's own arrangement.
: > "$CONF"
run "5. no default: a new design keeps the floating panels" new-design --open "$work/first.mitcad"
expect_line '^Dock state restored: .*browserDock floating.*commandDock floating|^Dock state restored: .*commandDock floating.*browserDock floating' \
  "5. the new design's Browser and Command panel floating"
if grep -Eq '^Dock state restored: .*docked: new window' "$UI_LOG"; then
  ui_fail "5. a floating panel was docked in the new design"
fi
echo "ok   5. nothing docked in the new design"

# Nothing kept again: first.mitcad opens with the Docked layout's own
# arrangement.
: > "$CONF"
run "6. Save As: a floating panel's title row follows the design's name" save-as --open "$work/first.mitcad" \
  --no-native-dialogs
[ -f "$work/renamed.mitcad" ] || ui_fail "6. the design saved as renamed.mitcad is not there"
[ -f "$work/fresh.mitcad" ] || ui_fail "6. the new design saved as fresh.mitcad is not there"
expect_line "^Design cue: 'renamed' .*; floating: browserDock$" "6. the floating Browser names renamed after Save As"
expect_line "^Design cue: 'fresh' .*; floating: browserDock$" "6. the floating Browser names fresh after the first save"
expect_line "^Parameters window design cue: 'renamed' teal$" "6. the open Parameters window names renamed after Save As"
expect_line "^Parameters window design cue: 'fresh' orange$" "6. the new design's Parameters window names fresh after the first save"

ui_finish 'UI Docked panel layouts test'
