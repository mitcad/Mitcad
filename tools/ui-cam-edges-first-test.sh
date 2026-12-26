#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.hpp app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp app/cam/MainWindowCam.cpp tools/ui-scripts/cam-select-chain.json
# Edges first in the milling outline picks (AF3b P3) through the real UI, on
# the plate of tools/ui-scripts/cam-select-chain.json (60 x 40 x 10, a
# 30 x 20 pocket 4 mm deep, its floor F2:bottom, Setup 1 on a router), seen
# from the front and above, where the plate's front top edge and the
# pocket's back floor edge run across the view:
#   - In Adaptive Clearing's Areas (faces, profiles and edges), a click
#     OFF logical pixels off an edge, farther than an edge's ordinary pick
#     width (6 on each side) but within the outline picks' (12), picks the
#     edge, not the face there: above and below the plate's front top edge,
#     and on the pocket's floor in front of its back edge (the floor's
#     outline, the case the user met). The hover there is the same pick.
#   - A click in a face's middle still picks the face.
#   - Contour's Outlines take the edge from as far.
#   - Other commands are unchanged: in Fillet's Edges the same click above
#     the front top edge picks the top face.
# Runs at device pixel ratio 1 and again at 2 (UI_SCALE, QT_SCALE_FACTOR).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-edges-first-test.sh

if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@"
  exit
fi

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
source "$here/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$here/../build"
WORK=$(mktemp -d "$(cd "$here/../build" && pwd)/ui-cam-edges-first.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
# How far off the edges the clicks are (logical pixels): beyond an edge's
# ordinary pick width (6 on each side), within the outline picks' (12).
OFF=9
FRONT_TOP='E{F1:side0|F1:top}'
FLOOR_BACK='E{F2:bottom|F2:side2}'

"$CLI" run "$here/ui-scripts/cam-select-chain.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; }

# edge_off name dy: the screen position dy logical pixels below the edge's
# pick place (above when negative).
edge_off() {
  local ex ey
  read -r ex ey <<< "$(ui_pick_at "edge F1.b0/$1")"
  echo "$ex" $((ey + $2 * UI_SCALE))
}

# hover_off name dy: the pointer dy logical pixels off the edge, slid along
# it to where the hover shows the edge and no height handle is under the
# pointer (the panel's handles stand along the stock's front); prints
# where.
hover_off() {
  local ex ey dx at new
  read -r ex ey <<< "$(edge_off "$1" "$2")"
  for dx in 0 40 -40 80 -80 120 -120 160 -160 200 -200; do
    at="$((ex + dx * UI_SCALE)) $ey"
    xdotool mousemove $(ui_view_at 3 50) > /dev/null
    ui_sync
    ui_mark
    xdotool mousemove $at > /dev/null
    ui_sync
    new=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
    if grep -qF "Command hover: edge $1 of F1.b0" <<< "$new" &&
      ! grep -qE '^Handle (hover|pointed) [^:]+ [a-z_]+' <<< "$new"; then
      echo "$at"
      return 0
    fi
  done
  ui_fail "no place $2 px off $1 where the hover shows the edge"
}

# start command: the milling command through the search, on Setup 1.
start() {
  ui_mark
  ui_step "$1" ui_command "$1"
  ui_expect_new "Command $1 started" "$1 open"
  ui_step "Setup 1" ui_choose_text "Panel $1 input setup" "Setup 1"
  ui_sync
}

# pick_off command label name dy: in a new panel of the command, a click dy
# pixels off the edge picks the edge.
pick_off() {
  start "$1"
  ui_mark
  ui_expect_log "Pick edge F1.b0/$3 at" "the edge can be picked"
  local at
  at=$(hover_off "$3" "$4") || ui_failed_within "$at"
  echo "ok   the hover $4 px off $3 shows the edge (at $at)"
  ui_mark
  ui_step "click there" xdotool click 1
  ui_expect_new "$1 $2: 1 edge [edge $3 of F1.b0]" "it picked the edge"
  ui_step "cancel (Esc)" ui_key Escape
  ui_sync
  ui_key Escape
  ui_expect_new "Command $1 cancelled" "nothing made"
}

echo "=== Device pixel ratio $UI_SCALE"
ui_start_display
ui_start_app --open "$WORK/plate.mitcad"
ui_step "front-top (the cube's edge)"      ui_click_logged "Orientation cube front-top"
ui_expect_log "Camera direction 0 0.707 -0.707" "seen from the front and above"
ui_step "fit (F6)"                         ui_key F6
ui_step "the Make workspace"               ui_workspace MAKE
ui_step "the CNC tab"                      ui_click_tab MAKE_CNC
ui_expect_log "Ribbon tab shown: MAKE_CNC" "the CNC tab shown"

echo "--- Adaptive Clearing: edges first"
pick_off "Adaptive Clearing" Areas "$FRONT_TOP" -$OFF
pick_off "Adaptive Clearing" Areas "$FRONT_TOP" $OFF
# On the floor, in front of its back edge (the back wall above it).
pick_off "Adaptive Clearing" Areas "$FLOOR_BACK" $OFF

echo "--- A face from its middle"
start "Adaptive Clearing"
ui_mark
ui_step "click the middle of the floor"    ui_click_pick "face F1.b0/F2:bottom"
ui_expect_new "Adaptive Clearing Areas: 1 face [face F2:bottom of F1.b0]" "it picked the face"
ui_step "cancel (Esc)"                     ui_key Escape
ui_sync
ui_key Escape
ui_expect_new "Command Adaptive Clearing cancelled" "nothing made"

echo "--- Contour: edges first too"
pick_off Contour Outlines "$FRONT_TOP" -$OFF

echo "--- Fillet unchanged: the face there"
ui_workspace DESIGN
ui_mark
ui_step "fillet (F)"                       ui_key f
ui_expect_new "Command Fillet started" "Fillet open"
ui_expect_log "Pick edge F1.b0/$FRONT_TOP at" "the edge can be picked"
ui_step "click $OFF px above $FRONT_TOP"   xdotool mousemove $(edge_off "$FRONT_TOP" -$OFF) click 1
ui_expect_new "Fillet Edges: 1 face [face F1:top of F1.b0]" "it picked the top face, not the edge"
ui_step "cancel (Esc)"                     ui_key Escape

ui_finish "edges first in the milling outline picks at device pixel ratio $UI_SCALE"
