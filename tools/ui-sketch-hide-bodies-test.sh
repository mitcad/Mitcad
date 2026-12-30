#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp
# check-all sources: app/commands/SketchCommands.cpp app/MainWindow.cpp app/MainWindowVisibility.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindowSection.cpp tools/cli
# Hide/Show Bodies and Fade Bodies while a 2D sketch is edited (mitcad#3236,
# GitHub mitcad/Mitcad#970), through the real UI, in the Docked and the
# Floating layout. Body1 is a 60 x 40 x 20 block; the component Part's
# box goes from 5 below to 5 above Body1's top face (an occurrence on both
# sides of the plane); a third box beside them is hidden in the Browser.
# Sketch2 lies on Body1's top face, with a circle.
#   - The Sketch Palette's Show section (mitcad#5804) has Bodies on Unconstrained's row and Above
#     sketch below it, above Snap to; Bodies is checked while the bodies are
#     shown.
#   - V in the idle sketch hides every body shown ("Bodies shown: none"),
#     not the 3D view's Hide/Show of the selection; the palette's Bodies is
#     cleared at once; V again shows Body1 and Part's box, the hidden box
#     stays hidden. The same with the circle selected, and with the box.
#   - With Above Sketch cleared, Part's box is cut with one cap; hidden, the
#     caps go too; shown again, the cap is back.
#   - Hidden, the Point tool next to a corner of Body1 adds a point without
#     projecting the corner (no snap); Line keeps its chain through V, and a
#     right click still ends the tool.
#   - Offset's panel stays open through V, its distance field takes V as a
#     letter; Project's panel too, and a click where Body1's edge was picks
#     nothing while the bodies are hidden, the edge once they are shown.
#   - The sketch's context menu offers Hide Bodies and Fade Bodies: faded,
#     the bodies are drawn see-through at Preferences › Sketch's Fade bodies
#     (90 % by default, 60 % set for the Floating run), and the Point tool
#     still projects Body1's front edge (at its middle); V then hides them (one choice), and the
#     menu's Fade Bodies again shows them as usual.
#   - Finish Sketch and Cancel Sketch show the bodies as usual again, and
#     the sketch opens again with them as usual.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-hide-bodies-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-hide-bodies.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# Sketch1 (F1) 60 x 40, Extrude1 (F2) 20 up: Body1 (F2.b0). Part (C1, its
# occurrence 15 up): Box (F3) 10 x 10 x 10 at (40, 25): F3.b0 from z 15 to
# 25. In the root: Box (F4) beside Body1, hidden: F4.b0. Sketch2 (F5) on
# Body1's top face (the sketch's x and y are the design's), a circle of 10
# at (20, 20).
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Part", "transform": {"translation": [0, 0, 15]}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [40, 25], "length": 10, "width": 10,
    "height": 10, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [70, 0], "length": 10, "width": 10,
    "height": 10, "operation": "new_body"}},
  {"cmd": "set_body_visible", "uid": "F4.b0", "visible": false},
  {"cmd": "sketch.create", "plane": {"face": "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})", "body": "F2.b0"}},
  {"cmd": "sketch.add_circle", "sketch": "F5", "center": [20, 20], "diameter": 10}
]
EOF
"$CLI" run "$WORK/model.json" --save "$WORK/bodies.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since_mark "text": whether a line logged after the mark has the text.
since_mark() { tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -qF -- "$1"; }

# expect_none "text" description: not logged since the mark, once the app
# has handled what was sent.
expect_none() {
  ui_sync
  since_mark "$1" && ui_fail "$2: '$1' logged"
  echo "ok   $2"
}

# expect_usual description: the last "Bodies shown" line has Body1 and
# Part's box, and not the box hidden in the Browser.
expect_usual() {
  local last=""
  for _ in $(seq 1 50); do
    last=$(grep -E '^Bodies shown: ' "$UI_LOG" | tail -1)
    if [[ $last == *F2.b0* && $last == *F3.b0* && $last != *F4.b0* ]]; then
      echo "ok   $1"
      return
    fi
    sleep 0.2
  done
  ui_fail "$1: the last line is '$last'"
}

# toggle_key "hidden"|"usual" description: V, and the bodies' look it
# gives.
toggle_key() {
  ui_mark
  ui_step "V"                                ui_key v
  ui_expect_new "Sketch bodies: $1" "$2"
  if [ "$1" = hidden ]; then
    ui_expect_new "Bodies shown: none" "$2: no body in the view"
  else
    expect_usual "$2: Body1 and Part's box shown again, the hidden box still hidden"
  fi
  since_mark "Hide/Show:" && ui_fail "$2: V ran the 3D view's Hide/Show"
  true
}

# edit_sketch: Sketch2 opened from the timeline, the view fitted.
edit_sketch() {
  ui_mark
  ui_double_click_expect "Timeline Sketch2" "Editing sketch F5 (Sketch2)" "Sketch2 is edited"
  ui_step "fit (F6)"                         ui_key F6
  ui_sync
}

# logged_y "Palette <name>": the y of its last logged place; and its x.
logged_y() { grep -E "^$1 at " "$UI_LOG" | tail -1 | sed 's/.* at [0-9]*,\([0-9]*\)$/\1/'; }
logged_x() { grep -E "^$1 at " "$UI_LOG" | tail -1 | sed 's/.* at \([0-9]*\),[0-9]*$/\1/'; }

# palette_click "Palette <name>": a click on a box of the Sketch Palette,
# which is first wheeled into the palette's view when it lies outside it:
# the Floating command card is shorter than the palette, which scrolls in it
# (mitcad#2872), and its scroll logs the places again.
palette_click() {
  local view vxy vsize vx vy vh y button
  for _ in $(seq 1 12); do
    view=$(grep -E '^Palette view at ' "$UI_LOG" | tail -1)
    y=$(logged_y "$1")
    [ -n "$view" ] && [ -n "$y" ] || break
    read -r _ _ _ vxy _ vsize <<< "$view"
    vx=${vxy%,*}
    vy=${vxy#*,}
    vh=${vsize#*x}
    if [ "$y" -lt $((vy + 8)) ]; then
      button=4 # above the view: wheel up
    elif [ "$y" -gt $((vy + vh - 8)) ]; then
      button=5 # below it: wheel down
    else
      break
    fi
    ui_mark
    # Near its left edge, over the boxes' labels: not over Dimension text's
    # drop-down or Look At on the right, which would take the wheel.
    xdotool mousemove $((X + (vx + 12) * UI_SCALE)) $((Y + (vy + vh / 2) * UI_SCALE)) click "$button"
    ui_expect_new "Palette scrolled to " "the palette scrolled towards ${1#Palette }"
    ui_sync
  done
  ui_mark
  ui_click_logged "$1"
}

# expect_places_settled: the palette's places logged last are those of its
# finished layout. The wrapped Project Body References as Construction gets
# its second line in a later pass, which moves the rows under it by a line;
# the places are logged again then (mitcad#6699).
expect_places_settled() {
  local row="" high text
  for _ in $(seq 1 50); do
    row=$(grep '^Palette body references row ' "$UI_LOG" | tail -1)
    read -r high text <<< "$(sed -n 's/.* row \([0-9]*\) px high, .* its text \([0-9]*\) px$/\1 \2/p' <<< "$row")"
    if [ -n "$text" ] && [ "$high" -ge "$text" ]; then
      echo "ok   the palette's places are logged with every row whole"
      return
    fi
    sleep 0.2
  done
  ui_fail "the palette's places were logged before its rows had their height: '$row'"
}

# run_layout docked|floating fade: the steps in that layout, with
# Preferences › Sketch's Fade bodies at `fade` percent (90: the default,
# not set).
run_layout() {
  local layout=$1 fade=$2 above below spatial
  echo "=== The $layout layout"
  cp "$WORK/bodies.mitcad" "$WORK/bodies-$layout.mitcad"
  if [ "$fade" != 90 ]; then
    mkdir -p "$UI_CONFIG/Mitcad"
    printf '\n[sketch]\nfadeBodies=%s\n' "$fade" >> "$UI_CONFIG/Mitcad/Mitcad.conf"
  fi
  ui_start_app "--chrome=$layout" --open "$WORK/bodies-$layout.mitcad"
  ui_step "fit (F6)"                         ui_key F6
  expect_usual "the design shows Body1 and Part's box, not the hidden box"
  ui_expect_log "Timeline Sketch2 at" "Sketch2 in the timeline"

  echo "--- The Sketch Palette"
  edit_sketch
  ui_expect_new "Palette paletteShowBodies at" "the palette has Bodies"
  ui_expect_log "Palette paletteShowAbove at" "and Above Sketch"
  ui_expect_log "Palette paletteShowUnconstrained at" "and Unconstrained"
  ui_expect_log "Palette paletteGrid at" "and Snap to's Grid"
  expect_places_settled
  # The Show section (mitcad#5804): Bodies on Unconstrained's row, Above
  # sketch on the row below, both above the Snap to section.
  bodies=$(logged_y "Palette paletteShowBodies")
  above=$(logged_y "Palette paletteShowAbove")
  free=$(logged_y "Palette paletteShowUnconstrained")
  grid=$(logged_y "Palette paletteGrid")
  [ "$bodies" = "$free" ] || ui_fail "Bodies (y $bodies) is not on Unconstrained's row (y $free)"
  [ "$bodies" -lt "$above" ] && [ "$above" -lt "$grid" ] ||
    ui_fail "Above Sketch (y $above) is not between Bodies (y $bodies) and Snap to's Grid (y $grid)"
  echo "ok   Bodies and Above Sketch are in the Show section, above Snap to"
  ui_expect_log "Palette Bodies shown" "Bodies checked as the sketch opens"

  echo "--- V in the idle sketch"
  toggle_key hidden "V hides the bodies"
  ui_expect_new "Palette Bodies hidden" "the palette's box cleared at once"
  toggle_key usual "V shows them again"
  ui_expect_new "Palette Bodies shown" "the palette's box checked at once"

  echo "--- With the circle selected"
  ui_step "click the circle"                 ui_sketch_click 25 20
  ui_sync
  toggle_key hidden "V hides the bodies with the circle selected"
  toggle_key usual "and shows them again"
  ui_step "Esc (clear the selection)"        ui_key Escape

  echo "--- The palette's box"
  ui_mark
  ui_step "clear Bodies"                     palette_click "Palette paletteShowBodies"
  ui_expect_new "Palette: Bodies unchecked" "the box cleared"
  ui_expect_new "Sketch bodies: hidden" "the box hides the bodies"
  ui_expect_new "Bodies shown: none" "no body in the view"
  ui_mark
  ui_step "V"                                ui_key v
  ui_expect_new "Sketch bodies: usual" "V shows them again"
  ui_expect_new "Palette Bodies shown" "and the box follows"

  echo "--- With Above Sketch cleared"
  ui_mark
  ui_step "clear Above Sketch"               palette_click "Palette paletteShowAbove"
  ui_expect_new "Hide Above Sketch on" "on"
  ui_expect_new "Section caps: 1 face(s)" "Part's box cut at the plane, with its cap"
  toggle_key hidden "V hides the cut bodies"
  ui_expect_new "Section caps: 0 face(s)" "their cap gone with them"
  toggle_key usual "V shows them again"
  ui_expect_new "Section caps: 1 face(s)" "still cut at the plane, with the cap"
  ui_mark
  ui_step "check Above Sketch"               palette_click "Palette paletteShowAbove"
  ui_expect_new "Section caps: none" "whole again"

  echo "--- No snaps to hidden bodies"
  toggle_key hidden "hidden"
  ui_mark
  ui_step "point (search)"                   ui_command "Point"
  ui_expect_new "Sketch tool Point" "the Point tool"
  ui_mark
  ui_step "click near Body1's corner (60, 0)" ui_sketch_click 59.7 0.3
  ui_expect_new "Added point p" "a point"
  expect_none "Projected the body" "the hidden corner was not projected"
  ui_step "end the tool (Esc)"               ui_key Escape

  echo "--- Mid-draw"
  ui_mark
  ui_step "line (L)"                         ui_key l
  ui_expect_new "Sketch tool Line" "the Line tool"
  ui_step "line: start"                      ui_sketch_click 5 35
  toggle_key usual "V mid-draw shows the bodies"
  ui_mark
  ui_step "line: end"                        ui_sketch_click 25 35
  ui_expect_new "Added line c" "the line in progress was ended by the click"
  toggle_key hidden "V while the chain goes on"
  ui_mark
  ui_step "right click"                      ui_sketch_click 30 10 3
  ui_expect_new "Sketch right-click: Esc of the tool" "a right click is still the tool's Esc"
  ui_step "end the tool (Esc)"               ui_key Escape
  ui_sync

  echo "--- Offset's panel"
  ui_mark
  ui_step "offset (O)"                       ui_key o
  ui_expect_new "Command Offset started" "Offset started"
  ui_step "pick the circle"                  ui_sketch_click 25 20
  ui_expect_new "Offset Curves: 1 sketch curve" "the circle picked"
  ui_expect_new "Preview Offset: ok" "offset previewed"
  toggle_key usual "V over Offset's panel shows the bodies"
  toggle_key hidden "and hides them again"
  expect_none "Command Offset cancelled" "Offset stays open"
  ui_mark
  ui_step "type 2v in the distance"          ui_type_in "Panel Offset input distance" "2v"
  expect_none "Sketch bodies: " "the field took V as a letter"
  ui_step "distance 2"                       ui_type_in "Panel Offset input distance" "2"
  ui_expect_new "Preview Offset: ok" "2 mm previewed"
  ui_step "cancel (Esc)"                     ui_key Escape
  ui_expect_new "Command Offset cancelled" "Offset cancelled"
  expect_none "Sketch bodies: usual" "the bodies stay hidden after the panel"

  # Project with Options… has Project's panel; Project (P) itself adds
  # each pick at once (mitcad#3836).
  echo "--- Project with Options…' panel"
  ui_mark
  ui_step "project with options (search)"    ui_command "Project with Options"
  ui_expect_new "Command Project with Options… started" "Project with Options… started"
  ui_mark
  ui_step "click where Body1's edge is"     ui_sketch_click 30 0
  expect_none "Project with Options… Geometry: 1" "nothing of the hidden bodies picked"
  toggle_key usual "V over Project with Options…' panel shows the bodies"
  ui_mark
  ui_step "click Body1's edge"               ui_sketch_click 30.3 0
  ui_expect_new "Project with Options… Geometry: 1" "the edge picked once shown"
  ui_step "cancel (Esc)"                     ui_key Escape
  ui_expect_new "Command Project with Options… cancelled" "Project with Options… cancelled"

  echo "--- Fade Bodies"
  ui_mark
  ui_step "right-click on the block"        ui_sketch_click 45 10 3
  ui_expect_new "Context menu: " "the sketch's menu"
  since_mark "Hide Bodies" || ui_fail "no Hide Bodies in the sketch's menu"
  since_mark "Fade Bodies" || ui_fail "no Fade Bodies in the sketch's menu"
  ui_mark
  ui_step "choose Fade Bodies"               ui_menu_choose "Fade Bodies"
  ui_expect_new "Sketch bodies: faded $fade%" "faded at Preferences' Fade bodies"
  ui_expect_new "View faded: 2 bodies at $fade%" "Body1 and Part's box drawn see-through"
  expect_none "Bodies shown: none" "still shown"
  ui_mark
  ui_step "point (search)"                   ui_command "Point"
  ui_expect_new "Sketch tool Point" "the Point tool"
  ui_mark
  # The front edge's middle: the corner (60, 40) can lie under the
  # orientation cube, and (60, 0) has a point of the sketch already.
  ui_step "click near the front edge's middle" ui_sketch_click 30.3 0.2
  ui_expect_new "Projected the body edge E{" "a faded edge is snapped to and projected"
  ui_expect_new "Added point p" "a point on it"
  ui_step "end the tool (Esc)"               ui_key Escape
  toggle_key hidden "V hides the faded bodies: one choice"
  ui_expect_new "View faded: none" "not faded meanwhile"
  toggle_key usual "V shows them as usual, not faded"
  ui_mark
  ui_step "right-click on the block"        ui_sketch_click 45 10 3
  ui_expect_new "Context menu: " "the sketch's menu"
  ui_step "choose Fade Bodies"               ui_menu_choose "Fade Bodies"
  ui_expect_new "View faded: 2 bodies at $fade%" "faded again"
  ui_mark
  ui_step "right-click on the block"        ui_sketch_click 45 10 3
  ui_expect_new "Context menu: " "the sketch's menu"
  ui_step "choose Fade Bodies"               ui_menu_choose "Fade Bodies"
  ui_expect_new "Sketch bodies: usual" "Fade Bodies again: as usual"
  ui_expect_new "View faded: none" "no body faded"

  echo "--- Finish Sketch and Cancel Sketch"
  toggle_key hidden "hidden before Finish Sketch"
  ui_mark
  ui_step "finish the sketch (Ctrl+Enter)"   ui_key ctrl+Return
  ui_expect_new "Sketch finished" "Sketch2 finished"
  ui_expect_new "Sketch bodies: usual" "the bodies as usual"
  expect_usual "Body1 and Part's box shown after Finish Sketch"
  edit_sketch
  ui_sync
  [ "$(grep -E '^Palette Bodies (shown|hidden)$' "$UI_LOG" | tail -1)" = "Palette Bodies shown" ] ||
    ui_fail "the palette's Bodies is cleared as the sketch opens again"
  expect_none "Bodies shown: none" "the sketch opens with the bodies as usual"
  toggle_key hidden "hidden before Cancel Sketch"
  ui_mark
  ui_step "Cancel Sketch (search)"           ui_command "Cancel Sketch"
  ui_expect_new "Sketch bodies: usual" "the bodies as usual"
  expect_usual "Body1 and Part's box shown after Cancel Sketch"
  ui_stop_app
}

ui_start_display
if ui_layout_part docked; then
  run_layout docked 90
fi
run_layout floating 60
ui_finish "UI sketch Hide/Show Bodies test"
