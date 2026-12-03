#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The sketch icons beside their neighbours (mitcad#2869, a follow-up of
# mitcad#2785): Create Sketch's violet pencil on the toolbar, the same pencil
# as the sketch feature's icon in the timeline; a one-off visual check, not a recurring test (its name is
# not ui-*-test.sh, so no check picks it up). MitCad starts with the demo
# block (a sketch and an extrusion in the timeline), the Solid tab is shown
# and the screen saved, the mouse off the window, on the dark and the light
# theme (Qt's GTK platform theme, MITCAD_TEST_COLOR_SCHEME):
#   <dir>/sketch-floating-strip-<theme>.png  the Floating toolbar (30) and the timeline strip (24)
#   <dir>/sketch-floating-list-<theme>.png   the same with the History list (16)
#   <dir>/sketch-docked-strip-<theme>.png    the Docked toolbar (32) and the strip
# and the app's logs beside them as .log. Before and after an icon change:
# run it once with UI_APP set to the older build's app.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-icon-look.sh <dir>

source "$(dirname "$0")/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-sketch-icon-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
trap 'ui_cleanup' EXIT

# picture layout presentation theme: a start in the layout, the timeline's
# presentation (strip or list, Preferences > Display > Timeline) and the
# theme, the Solid tab's screen saved.
picture() {
  local layout=$1 presentation=$2 theme=$3 name=sketch-$1-$2-$3
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[timeline]\npresentation=%s\n' "$presentation" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  export MITCAD_TEST_COLOR_SCHEME=$theme
  ui_start_app --no-mcp --demo --no-native-dialogs --chrome="$layout"
  ui_step "the Solid tab"                 ui_click_tab "SOLID"
  ui_expect_log "Ribbon SOLID/CREATE at" "$layout, $presentation, $theme: the Create group"
  xdotool mousemove 5000 5000
  ui_sync
  sleep 1
  ui_capture "$DIR/$name.png"
  echo "ok   $DIR/$name.png"
  cp -f "$UI_LOG" "$DIR/$name.log"
  ui_stop_app
}

ui_start_display
# The dark theme first: the owner judges the icon there first.
for theme in dark light; do
  picture floating strip "$theme"
  picture floating list "$theme"
  picture docked strip "$theme"
done
ui_finish "Sketch icon pictures in $DIR"
