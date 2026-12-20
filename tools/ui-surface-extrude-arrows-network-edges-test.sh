#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/Selection.cpp app/framework/OpeningEdges.cpp
# check-all sources: core/model/src/features/boundary_surface.rs core/model/src/features/sheet_edges.rs
# check-all sources: core/model/src/features/extrude.rs geometry/src/surface_fills.cpp tools/cli
# Surface Extrude's distance arrows and Boundary Surface's Network of body
# edges (mitcad#3534, GitHub mitcad/Mitcad#1192) through the real UI, on
# designs that mitcad-cli makes:
#   - Surface Extrude, in the Floating and the Docked layout: a rectangle's
#     profile One Side with Flip (its arrow points down, a typed 12 mm
#     moves its knob, a drag sets Distance and moves the knob with it);
#     the spline of the report Symmetric at 60 mm (two mirrored arrows,
#     the drag of the lower one sets Distance, both knobs follow); edited,
#     each feature's arrows stand at the committed values; the rectangle's
#     changed to Two Sides, each distance with its arrow (7 mm up, 4 mm
#     down, the second dragged); edited again, the arrows at the saved
#     values.
#   - Boundary Surface › Type › Network: a surface body of an extruded
#     spline (two curved open edges, two straight ones) runs through four
#     clicks: the curved pair in Curves One Way, the straight pair in
#     Crossing Curves; reopened it previews again and saves the same
#     curves in the same order. A box's named edges, two each way; open
#     edges with a 3D sketch's line; a 3D sketch's line far off: the
#     panel says that the curves do not meet. The saved definitions hold
#     one entry per click, in click order: an open edge by its opening and
#     a point on it, a named edge by its name, a sketch curve by its sketch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-extrude-arrows-network-edges-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-surface-extrude-arrows-network-edges.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# Sketch1 (F1): a 60 x 40 rectangle; Sketch2 (F2): the spline of the
# report (c1), 160 mm across.
cat > "$WORK/extrude.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [180, 0], "width": 60, "height": 40},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.spline", "sketch": "F2", "points": [[0, 0], [80, 30], [160, 0]]}
]
EOF
"$CLI" run "$WORK/extrude.json" --save "$WORK/extrude.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli extrude"; }

# Sketch1 (F1): a spline (c1) from (0, 0) to (40, 0); Extrude1 (F2): its
# surface 30 mm each way (F2.b0: the curved open edges at z = -30 and 30,
# the straight ones at x = 0 and 40); Box1 (F3); 3DSketch1 (F4): a line
# (c3) across the straight edges at z = 10; 3DSketch2 (F5): a line (c3)
# far from everything.
cat > "$WORK/network.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.spline", "sketch": "F1", "points": [[0, 0], [20, 8], [40, 0]]},
  {"cmd": "add_feature", "def": {"type": "extrude", "curves": {"sketch": "F1", "curves": ["c1"]},
   "extent": {"type": "symmetric", "distance": 30}, "operation": "new_body", "surface": true}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [60, 0], "length": 20, "width": 10,
   "height": 5, "operation": "new_body"}},
  {"cmd": "sketch3d.create"},
  {"cmd": "sketch3d.add_line", "sketch": "F4", "start": [-5, 0, 10], "end": [45, 0, 10]},
  {"cmd": "sketch3d.create"},
  {"cmd": "sketch3d.add_line", "sketch": "F5", "start": [100, 100, 50], "end": [110, 100, 50]}
]
EOF
NET=$WORK/network.mitcad
"$CLI" run "$WORK/network.json" --save "$NET" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli network"; }

# expect_file file 'python expression of doc' expected what
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}

# screen dx dy dz: the way the view shows the direction (dx, dy, dz), from
# the newest camera line: "x y", x to the right and y down on the screen
# (unit), as tools/ui-handle-step-test.sh works it out.
screen() {
  local camera
  camera=$(grep -o 'Camera direction [-0-9.]* [-0-9.]* [-0-9.]* up [-0-9.]* [-0-9.]* [-0-9.]*' "$UI_LOG" | tail -1)
  [ -n "$camera" ] || ui_fail "no camera logged"
  echo "$camera" | awk -v x="$1" -v y="$2" -v z="$3" '{
    a = $3; b = $4; c = $5; p = $7; q = $8; s = $9
    n = sqrt(a * a + b * b + c * c); a /= n; b /= n; c /= n
    k = p * a + q * b + s * c; p -= k * a; q -= k * b; s -= k * c
    n = sqrt(p * p + q * q + s * s); p /= n; q /= n; s /= n
    rx = b * s - c * q; ry = c * p - a * s; rz = a * q - b * p
    n = sqrt(x * x + y * y + z * z); x /= n; y /= n; z /= n
    u = x * rx + y * ry + z * rz; v = -(x * p + y * q + z * s); l = sqrt(u * u + v * v)
    if (l < 1e-6) { exit 1 }
    printf "%.6f %.6f\n", u / l, v / l }' || ui_fail "($1, $2, $3) points at the eye"
}

# drag_along key pixels: drags Surface Extrude's arrow `key` (distance,
# distance.0, distance2, ...) along the way the view shows it by `pixels`,
# away from its start (the value grows), as tools/ui-handle-step-test.sh
# does.
drag_along() {
  local way ux uy fx fy dx dy sx sy i
  way=$(grep -F "Arrow direction Surface Extrude $1: " "$UI_LOG" | tail -1 | sed 's/.*: //' | tr ',' ' ')
  [ -n "$way" ] || ui_fail "no direction logged for the arrow $1"
  # shellcheck disable=SC2086 # three numbers
  read -r ux uy <<< "$(screen $way)"
  read -r dx dy sx sy <<< "$(awk -v ux="$ux" -v uy="$uy" -v p="$2" '
    function near(v) { return v < 0 ? int(v - 0.5) : int(v + 0.5) }
    BEGIN { printf "%d %d %d %d", near(ux * p), near(uy * p), near(-uy * 6), near(ux * 6) }')"
  read -r fx fy <<< "$(ui_logged_at "Manipulator Surface Extrude $1")"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  sleep 0.08
  xdotool mousemove $((fx + sx)) $((fy + sy))
  for i in 1 2 3 4 5 6 7 8; do
    sleep 0.08
    xdotool mousemove $((fx + sx * (8 - i) / 8 + dx * i / 8)) $((fy + sy * (8 - i) / 8 + dy * i / 8))
  done
  ui_sync
  xdotool mouseup 1
}

# arrow_left_of_card key: in the Floating layout the command card (x from
# about 968 in the 1280 wide window; from below the orientation cube's axis
# triad down since mitcad#5669) covered the rectangle's downward arrow
# after the fit: zoomed out about a point of the view left of the
# rectangle, a wheel notch at a time, until Surface Extrude's arrow `key`
# (its places are logged again when the view comes to rest) lies well left
# of the card, as tools/ui-measure-test.sh's body2_left_of_card does.
arrow_left_of_card() {
  local ax ay
  for _ in $(seq 1 12); do
    read -r ax _ <<< "$(ui_logged_at "Manipulator Surface Extrude $1")"
    [ $((ax - X)) -lt $((900 * UI_SCALE)) ] && break
    xdotool mousemove $((X + 450 * UI_SCALE)) $((Y + 450 * UI_SCALE)) click 5
    ui_sync
    sleep 0.3
  done
  read -r ax ay <<< "$(ui_logged_at "Manipulator Surface Extrude $1")"
  [ $((ax - X)) -lt $((900 * UI_SCALE)) ] || ui_fail "the arrow $1 stays under the command card at $ax,$ay"
  echo "ok   the arrow $1 left of the command card"
}

# DRAGGED: the value the last drag of Surface Extrude's `key` input set.
DRAGGED=""
dragged() {
  ui_expect_new "Manipulator Surface Extrude $1 dragged to " "$2: released"
  DRAGGED=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Manipulator Surface Extrude $1 dragged to " | tail -1 |
    sed 's/.* dragged to //')
  [ -n "$DRAGGED" ] || ui_fail "$2: no value dragged to"
  echo "ok   $2: dragged to $DRAGGED"
}

# expect_knob key z description: the newest place of Surface Extrude's
# arrow `key` logged since the mark has its knob at height z (within
# 1e-4 mm: every arrow here stands on a sketch in the XY plane), waited
# for.
expect_knob() {
  local line z=""
  for _ in $(seq 1 40); do
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Handle world Surface Extrude $1: " | tail -1)
    z=$(sed -n 's/.* knob [-0-9.]*,[-0-9.]*,\([-0-9.]*\), color .*/\1/p' <<< "$line")
    if [ -n "$z" ] && awk -v a="$z" -v b="$2" 'BEGIN { d = a - b; exit !(d * d < 1e-8) }'; then
      echo "ok   $3 (knob at z = $z)"
      return
    fi
    sleep 0.2
  done
  ui_fail "$3: the knob of $1 is at z = '${z:-none}', expected $2"
}

# negated value: the value with its sign turned.
negated() { awk -v v="$1" 'BEGIN { printf "%.10g", -v }'; }

# grown value than description: the dragged value is larger than before.
grown() {
  awk -v a="$1" -v b="$2" 'BEGIN { exit !(a > b + 1e-9) }' || ui_fail "$3: dragged to $1, not past $2"
}

# expect_row INPUT shown|hidden description: Boundary Surface's panel row
# INPUT as the panel laid it out last.
expect_row() {
  local line=""
  for _ in $(seq 1 30); do
    line=$(grep -F "Panel Boundary Surface input $1 at " "$UI_LOG" | tail -1)
    if [ "$2" = hidden ]; then
      [[ $line == *"(hidden)" ]] && { echo "ok   $3"; return; }
    else
      [ -n "$line" ] && [[ $line != *"(hidden)" ]] && { echo "ok   $3"; return; }
    fi
    sleep 0.2
  done
  ui_fail "$3: Panel Boundary Surface input $1 is not $2 (${line:-never laid out})"
}

# The name of the last logged edge pick whose name holds both faces.
edge_of() {
  grep -F "Pick edge" "$UI_LOG" | grep -F -- "$1" | grep -F -- "$2" | tail -1 |
    sed -n 's/^Pick edge [^/]*\/\(.*\) at [0-9]*,[0-9]*$/\1/p'
}

# pick_box_edge side description: the box's top edge along `side`.
pick_box_edge() {
  local edge
  edge=$(edge_of "F3:$1" "F3:top")
  [ -n "$edge" ] || ui_fail "no pick place logged for the box's top edge along $1"
  ui_step "$2"                             ui_click_pick "$edge"
}

ui_start_display

# --- Surface Extrude's arrows, in each layout
extrude_case() {
  local layout=$1 file="$WORK/extrude-$1.mitcad" one sym two
  cp "$WORK/extrude.mitcad" "$file"
  echo "=== Surface Extrude's arrows ($layout)"
  ui_start_app --chrome="$layout" --open "$file"
  ui_step "fit (F6)"                       ui_key F6
  ui_sync

  echo "--- One Side with Flip: the rectangle's profile"
  ui_mark
  ui_step "surface extrude (search)"       ui_command "Surface Extrude"
  ui_expect_new "Manipulator Surface Extrude distance at " "$layout: Distance has an arrow"
  ui_expect_new "Preview Surface Extrude: ok" "$layout: the rectangle's walls previewed"
  ui_mark
  ui_step "Flip"                           ui_click_logged "Panel Surface Extrude input flip"
  ui_expect_new "Arrow direction Surface Extrude distance: 0.000,0.000,-1.000" "$layout: Flip turns the arrow down"
  ui_step "distance 12"                    ui_type_in "Panel Surface Extrude input distance" "12"
  expect_knob distance -12 "$layout: a typed 12 mm moves the knob"
  ui_wait_idle
  ui_sync
  if [ "$layout" = floating ]; then
    arrow_left_of_card distance
  fi
  ui_mark
  ui_step "drag Distance's arrow"          drag_along distance 40
  dragged distance "$layout: Distance dragged"
  one=$DRAGGED
  grown "$one" 12 "$layout: the drag lengthens the walls"
  expect_knob distance "$(negated "$one")" "$layout: the knob follows the dragged Distance"
  ui_expect_new "Preview Surface Extrude: ok" "$layout: the dragged walls previewed"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added surface extrude of 1 profiles and 0 curves" "$layout: the walls added"

  echo "--- Symmetric: the spline of the report at 60 mm"
  ui_mark
  ui_step "surface extrude (search)"       ui_command "Surface Extrude"
  ui_expect_new "Panel Surface Extrude input profiles at " "$layout: the panel laid out"
  ui_step "the profiles input"             ui_click_logged "Panel Surface Extrude input profiles"
  ui_step "the spline"                     ui_click_logged "Sketch entity F2/c1"
  ui_step "Symmetric"                      ui_choose_text "Panel Surface Extrude input direction" "Symmetric"
  ui_step "distance 60"                    ui_type_in "Panel Surface Extrude input distance" "60"
  expect_knob distance.0 60 "$layout: Symmetric's upper arrow at 60 mm"
  expect_knob distance.1 -60 "$layout: Symmetric's lower arrow mirrored at 60 mm"
  ui_expect_new "Arrow direction Surface Extrude distance.1: 0.000,0.000,-1.000" "$layout: the lower arrow points down"
  ui_expect_new "Preview Surface Extrude: ok" "$layout: the spline's surface previewed"
  # At 60 mm each way the arrows reach the edges of the view, which was
  # fitted to the flat sketches (the upper one under the Floating layout's
  # toolbar cards): dragged from 30 mm, each arrow is well inside it.
  ui_mark
  ui_step "distance 30"                    ui_type_in "Panel Surface Extrude input distance" "30"
  expect_knob distance.1 -30 "$layout: the lower arrow at 30 mm"
  ui_wait_idle
  ui_sync
  ui_mark
  ui_step "drag the lower arrow"           drag_along distance.1 30
  dragged distance "$layout: the lower arrow sets Distance"
  sym=$DRAGGED
  grown "$sym" 30 "$layout: the drag lengthens both ways"
  expect_knob distance.0 "$sym" "$layout: the upper knob follows"
  expect_knob distance.1 "$(negated "$sym")" "$layout: the lower knob is where it was dropped"
  ui_expect_new "Preview Surface Extrude: ok" "$layout: the dragged surface previewed"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added surface extrude of 0 profiles and 1 curves" "$layout: the spline's surface added"

  echo "--- Extrude2 edited: its arrows at the committed Distance"
  ui_double_click_expect "Timeline Extrude2" "Editing F4 with Surface Extrude" "$layout: Extrude2 is edited"
  expect_knob distance.0 "$sym" "$layout: the upper arrow at the saved Distance"
  expect_knob distance.1 "$(negated "$sym")" "$layout: the lower arrow at the saved Distance"
  # The upper arrow dragged from 20 mm, inside the view (above).
  ui_mark
  ui_step "distance 20"                    ui_type_in "Panel Surface Extrude input distance" "20"
  expect_knob distance.0 20 "$layout: the upper arrow at 20 mm"
  ui_wait_idle
  ui_sync
  ui_mark
  ui_step "drag the upper arrow"           drag_along distance.0 20
  dragged distance "$layout: the upper arrow sets Distance"
  sym=$DRAGGED
  grown "$sym" 20 "$layout: the upper arrow lengthens both ways"
  expect_knob distance.1 "$(negated "$sym")" "$layout: the lower knob follows"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited F4" "$layout: Extrude2 saved"

  echo "--- Extrude1 edited: Two Sides, each distance with its arrow"
  ui_double_click_expect "Timeline Extrude1" "Editing F3 with Surface Extrude" "$layout: Extrude1 is edited"
  ui_expect_new "Arrow direction Surface Extrude distance: 0.000,0.000,-1.000" "$layout: Flip loaded"
  expect_knob distance "$(negated "$one")" "$layout: the arrow at the saved, flipped Distance"
  ui_step "Two Sides"                      ui_choose_text "Panel Surface Extrude input direction" "Two Sides"
  ui_step "distance 7"                     ui_type_in "Panel Surface Extrude input distance" "7"
  ui_step "distance 2: 4"                  ui_type_in "Panel Surface Extrude input distance2" "4"
  expect_knob distance 7 "$layout: Distance's arrow up at 7 mm"
  expect_knob distance2 -4 "$layout: Distance 2's arrow down at 4 mm"
  ui_wait_idle
  ui_sync
  ui_mark
  ui_step "drag Distance 2's arrow"        drag_along distance2 30
  dragged distance2 "$layout: Distance 2 dragged"
  two=$DRAGGED
  grown "$two" 4 "$layout: the drag lengthens the second side"
  expect_knob distance 7 "$layout: Distance's arrow stays"
  ui_expect_new "Preview Surface Extrude: ok" "$layout: the two sides previewed"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited F3" "$layout: Extrude1 saved with two sides"

  echo "--- Both edited again: the arrows at the saved values"
  ui_double_click_expect "Timeline Extrude1" "Editing F3 with Surface Extrude" "$layout: Extrude1 again"
  expect_knob distance 7 "$layout: Distance's arrow at 7 mm"
  expect_knob distance2 "$(negated "$two")" "$layout: Distance 2's arrow at the dragged value"
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Surface Extrude cancelled" "$layout: nothing changed"
  ui_double_click_expect "Timeline Extrude2" "Editing F4 with Surface Extrude" "$layout: Extrude2 again"
  expect_knob distance.0 "$sym" "$layout: the upper arrow at the dragged value"
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Surface Extrude cancelled" "$layout: nothing changed"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "$layout: a recompute failed"
  ui_crashed && ui_fail "the application crashed"
  ui_stop_app
}

extrude_case floating
extrude_case docked

# --- Boundary Surface's Network of edges
# network: Boundary Surface started with Type set to Network.
network() {
  ui_mark
  ui_step "boundary surface (search)"      ui_command "Boundary Surface"
  ui_expect_new "Panel Boundary Surface input mode at " "the panel laid out"
  ui_step "Type: Network"                  ui_choose_text "Panel Boundary Surface input mode" "Network"
  expect_row u shown "Curves One Way shown"
  expect_row v shown "Crossing Curves shown"
}

echo "=== Boundary Surface › Network of edges"
ui_start_app --open "$NET"
ui_step "fit (F6)"                         ui_key F6

echo "--- The rim of a surface: four open edges, two each way"
network
ui_step "Curves One Way"                   ui_click_logged "Panel Boundary Surface input u"
ui_step "the lower curved edge"            ui_click_pick ',-30],"opening"'
ui_step "the upper curved edge"            ui_click_pick ',30],"opening"'
ui_step "Crossing Curves"                  ui_click_logged "Panel Boundary Surface input v"
ui_step "the straight edge at x = 0"       ui_click_pick 'F2.b0/{"at":[0,'
ui_mark
ui_step "the straight edge at x = 40"      ui_click_pick 'F2.b0/{"at":[40,'
ui_expect_new "Preview Boundary Surface: ok" "the four open edges preview a surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added boundary surface through 2 by 2 curves" "the rim's surface added"
ui_expect_log "(F6.b0): volume 0.000 mm3" "the network's surface, a surface body"

echo "--- BoundarySurface1 reopened: both groups in their order"
ui_double_click_expect "Timeline BoundarySurface1" "Editing F6 with Boundary Surface" "BoundarySurface1 is edited"
expect_row u shown "Curves One Way shown for the loaded network"
ui_expect_new "Preview Boundary Surface: ok" "the loaded edges preview the surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F6" "BoundarySurface1 saved as it is"

echo "--- Open edges with a 3D sketch's line"
network
ui_step "Curves One Way"                   ui_click_logged "Panel Boundary Surface input u"
ui_step "the lower curved edge"            ui_click_pick ',-30],"opening"'
ui_step "3DSketch1's line"                 ui_click_logged "Sketch entity F4/c3"
ui_step "Crossing Curves"                  ui_click_logged "Panel Boundary Surface input v"
ui_step "the straight edge at x = 0"       ui_click_pick '{"at":[0,'
ui_mark
ui_step "the straight edge at x = 40"      ui_click_pick '{"at":[40,'
ui_expect_new "Preview Boundary Surface: ok" "open edges and a sketch line preview a surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added boundary surface through 2 by 2 curves" "the mixed network added"

echo "--- A box's named edges"
network
ui_step "Curves One Way"                   ui_click_logged "Panel Boundary Surface input u"
pick_box_edge side0 "the box's top edge along side0"
pick_box_edge side2 "the box's top edge along side2"
ui_step "Crossing Curves"                  ui_click_logged "Panel Boundary Surface input v"
pick_box_edge side1 "the box's top edge along side1"
ui_mark
pick_box_edge side3 "the box's top edge along side3"
ui_expect_new "Preview Boundary Surface: ok" "the box's top edges preview a surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added boundary surface through 2 by 2 curves" "the box's network added"

echo "--- A crossing curve far off: the curves do not meet"
network
ui_step "Curves One Way"                   ui_click_logged "Panel Boundary Surface input u"
pick_box_edge side0 "the box's top edge along side0"
pick_box_edge side2 "the box's top edge along side2"
ui_step "Crossing Curves"                  ui_click_logged "Panel Boundary Surface input v"
pick_box_edge side1 "the box's top edge along side1"
ui_mark
ui_step "3DSketch2's line"                 ui_click_logged "Sketch entity F5/c3"
ui_expect_new "do not meet crossing curves" "the panel says that the curves do not meet"
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Boundary Surface cancelled" "nothing added"

ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $NET" "saved"
# Each entry's kind: an open edge "open", a named edge "edge", a sketch
# curve "sketch"; the rim's curves one way by their height, in click order.
KINDS='[([("open" if "openings" in e else "edge" if "edges" in e else "sketch") for e in f["u"]], [("open" if "openings" in e else "edge" if "edges" in e else "sketch") for e in f["v"]]) for f in doc["features"] if f["type"] == "boundary_surface"]'
expect_file "$NET" "$KINDS" \
  "[(['open', 'open'], ['open', 'open']), (['open', 'sketch'], ['open', 'open']), (['edge', 'edge'], ['edge', 'edge'])]" \
  "one entry per click: open edges, a sketch line, named edges"
expect_file "$NET" \
  '[round(e["openings"][0]["at"][0][2]) for e in [f for f in doc["features"] if f["type"] == "boundary_surface"][0]["u"]]' \
  "[-30, 30]" "the rim's curves one way in click order, after the edit too"
expect_file "$NET" \
  '[round(e["openings"][0]["at"][0][0]) for e in [f for f in doc["features"] if f["type"] == "boundary_surface"][0]["v"]]' \
  "[0, 40]" "the rim's crossing curves in click order"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_crashed && ui_fail "the application crashed"
ui_stop_app
ui_finish "Surface Extrude arrows and Boundary Surface networks of edges"
