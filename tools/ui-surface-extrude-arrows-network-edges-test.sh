#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/Selection.cpp core/model/src/features/extrude.rs tools/cli
# Surface Extrude's distance arrows (mitcad#3534, GitHub mitcad/Mitcad#1192)
# through the real UI, on a design that mitcad-cli makes (Boundary Surface's
# Network of edges: tools/ui-boundary-network-edges-test.sh):
#   - Surface Extrude, in the Floating and the Docked layout: a rectangle's
#     profile One Side with Flip (its arrow points down, a typed 12 mm
#     moves its knob, a drag sets Distance and moves the knob with it);
#     the spline of the report Symmetric at 60 mm (two mirrored arrows,
#     the drag of the lower one sets Distance, both knobs follow); edited,
#     each feature's arrows stand at the committed values; the rectangle's
#     changed to Two Sides, each distance with its arrow (7 mm up, 4 mm
#     down, the second dragged); edited again, its arrows at the saved
#     values.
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

  echo "--- Extrude1 edited again: the arrows at the saved values"
  ui_double_click_expect "Timeline Extrude1" "Editing F3 with Surface Extrude" "$layout: Extrude1 again"
  expect_knob distance 7 "$layout: Distance's arrow at 7 mm"
  expect_knob distance2 "$(negated "$two")" "$layout: Distance 2's arrow at the dragged value"
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Surface Extrude cancelled" "$layout: nothing changed"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "$layout: a recompute failed"
  ui_crashed && ui_fail "the application crashed"
  ui_stop_app
}

extrude_case floating
if ui_layout_part docked; then
  extrude_case docked
fi

ui_finish "Surface Extrude arrows"
