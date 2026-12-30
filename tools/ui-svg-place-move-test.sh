#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSvgPlace.cpp app/files/MainWindowFiles.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp core/sketch/src/svg.rs core/model-api/src/sketch.rs tools/cli
# Insert SVG's middle handle (mitcad#5901, GitHub mitcad/Mitcad#1843)
# through the real UI, with the test drawing of core/model/data/svg (100 x
# 60 mm) at Scale 0.5 (50 x 30 mm): a square at the middle of the drawing's
# box ("Manipulator Insert SVG x+y", the plane handle of Lower left at X
# with Lower left at Y) moves the drawing in the sketch plane.
#   - XY of a new design, in the Docked and the Floating layout: Lower
#     left at X 10 and Y 20 typed put the square's point at the box's
#     middle (35, 35, 0), the corners' knobs at the box's corners. The
#     square dragged: Scale and the size stay, Lower left at X and Y change
#     by the sketch distance the dragged pixels make on the box as it is on
#     the screen (its corners' knobs; to the drag's step and three pixels),
#     every knob moves by that change and stays at its corner, the square
#     at the middle. Typed again, Lower left moves the square with the
#     drawing. Cancel (Docked) inserts nothing: nothing to undo. OK inserts
#     the drawing where the drag left it, one undo step ("Insert logo.svg");
#     into the edited sketch (Docked) a drag and OK are one undo step too
#     ("Insert SVG into Sketch1"), the sketch staying open.
#   - A model face (a 120 x 80 x 20 plate's top face selected) and a
#     construction plane 30 degrees from XY through the Y axis (selected,
#     then its sketch edited), designs mitcad-cli makes: the same drag
#     checks with the knobs on the face (20 mm up) or the plane, a 50 x 30
#     mm rectangle; OK inserts there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-svg-place-move-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
SOURCE="$ROOT/core/model/data/svg/logo.svg"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-svg-place-move.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
cp "$SOURCE" "$WORK/logo.svg"

PANEL="Insert SVG"
MIDDLE_KEY="$PANEL x+y"
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
TOP="F2:end($R)"

cat > "$WORK/plate.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [150, 0], "width": 120, "height": 80},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}
]
EOF
cat > "$WORK/plane.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "angle", "line": "y", "angle": "30 deg", "plane": "xy"}}}
]
EOF
for design in plate plane; do
  "$CLI" run "$WORK/$design.json" --save "$WORK/$design.mitcad" > "$WORK/cli-$design.log" 2>&1 ||
    { cat "$WORK/cli-$design.log"; ui_fail "mitcad-cli $design"; }
done

# preview: sets PREVIEW to the newest "Insert SVG preview: scale S, lower
# left at (X, Y), W x H mm, upper right at (U, V)" since the mark as
# "S X Y W H U V".
preview() {
  PREVIEW=""
  for _ in $(seq 1 30); do
    PREVIEW=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
      sed -n 's/^Insert SVG preview: scale \([-0-9.e+]*\), lower left at (\([-0-9.e+]*\), \([-0-9.e+]*\)), \([-0-9.e+]*\) x \([-0-9.e+]*\) mm, upper right at (\([-0-9.e+]*\), \([-0-9.e+]*\))$/\1 \2 \3 \4 \5 \6 \7/p' |
      tail -1)
    [ -n "$PREVIEW" ] && return
    sleep 0.2
  done
  ui_fail "no preview of the drawing since the mark"
}

# world corner: "x y z" of the newest "Handle world Insert SVG
# scale.<corner>: origin …, knob x,y,z, color …" since the mark.
world() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Handle world $PANEL scale.$1: origin " | tail -1 |
    sed -n 's/.*, knob \([-0-9.]*\),\([-0-9.]*\),\([-0-9.]*\), color .*/\1 \2 \3/p'
}

# middle_world: "x y z" of the newest "Handle world Insert SVG x+y: plane
# at x,y,z, color …" since the mark (the middle's square's point).
middle_world() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Handle world $MIDDLE_KEY: plane at " | tail -1 |
    sed -n 's/.*: plane at \([-0-9.]*\),\([-0-9.]*\),\([-0-9.]*\), color .*/\1 \2 \3/p'
}

# at text: "x y" of the newest "<text> at x,y" since the mark (window
# pixels).
at() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1 at " | tail -1 |
    sed -n 's/.* at \([-0-9]*\),\([-0-9]*\)$/\1 \2/p'
}

# placed_now what: once the panel has handled what came since the mark and
# two reads a sync apart agree: PREVIEW, KNOBS (the four corners' knobs in
# the design, "x y z" each: 0 top left, 1 top right, 2 bottom right, 3
# bottom left), MIDDLE (the middle's square's point in the design) and
# SCREEN (the knobs of corners 0, 2 and 3 on the screen, window pixels).
placed_now() {
  local last="" now c
  ui_expect_new "Handle world $PANEL scale.3: origin " "$1: the corners' handles placed"
  ui_expect_new "Handle world $MIDDLE_KEY: plane at " "$1: the middle's square placed"
  for _ in $(seq 1 20); do
    ui_wait_idle
    ui_sync
    preview
    KNOBS=$(echo $(for c in 0 1 2 3; do world "$c"; done))
    MIDDLE=$(echo $(middle_world))
    SCREEN=$(echo $(at "Arrow knob $PANEL scale.0") $(at "Arrow knob $PANEL scale.2") $(at "Arrow knob $PANEL scale.3"))
    now="$PREVIEW|$KNOBS|$MIDDLE|$SCREEN"
    if [ "$(wc -w <<< "$KNOBS")" -eq 12 ] && [ "$(wc -w <<< "$MIDDLE")" -eq 3 ] &&
      [ "$(wc -w <<< "$SCREEN")" -eq 6 ] && [ "$now" = "$last" ]; then
      return
    fi
    last=$now
  done
  ui_fail "$1: the drawing's handles did not settle: knobs '$KNOBS', middle '$MIDDLE', screen '$SCREEN'"
}

# box_shape what: the knobs make a W x H rectangle (the preview's size):
# the top edge W, the left edge H at a right angle to it, the right edge as
# the left one; the middle's square at the middle of the top left and the
# bottom right knobs.
box_shape() {
  awk -v k="$KNOBS" -v m="$MIDDLE" -v p="$PREVIEW" 'BEGIN { split(k, a, " "); split(m, c, " "); split(p, s, " ");
    w = s[4]; h = s[5];
    for (i = 1; i <= 3; i++) { t[i] = a[3 + i] - a[i]; l[i] = a[i] - a[9 + i]; r[i] = a[3 + i] - a[6 + i] }
    top = sqrt(t[1] ^ 2 + t[2] ^ 2 + t[3] ^ 2); left = sqrt(l[1] ^ 2 + l[2] ^ 2 + l[3] ^ 2);
    dot = t[1] * l[1] + t[2] * l[2] + t[3] * l[3];
    same = (r[1] - l[1]) ^ 2 + (r[2] - l[2]) ^ 2 + (r[3] - l[3]) ^ 2;
    if (!((top - w) ^ 2 < 1e-9 && (left - h) ^ 2 < 1e-9 && dot ^ 2 < 1e-6 && same < 1e-9)) exit 1;
    for (i = 1; i <= 3; i++) if ((c[i] - (a[i] + a[6 + i]) / 2) ^ 2 > 4e-10) exit 2 }'
  case $? in
    0) echo "ok   $1" ;;
    1) ui_fail "$1: the knobs at '$KNOBS' are no rectangle of the preview's size ('$PREVIEW')" ;;
    *) ui_fail "$1: the middle's square at '$MIDDLE', not between the knobs '$KNOBS'" ;;
  esac
}

# on_xy what: on XY of a new design the sketch point (u, v) is the design
# point (u, v, 0): each knob at its corner of the box the preview gives,
# the middle's square at its middle, to the log's six places.
on_xy() {
  local s x y u v expected
  read -r s x y _ _ u v <<< "$PREVIEW"
  expected=$(awk -v x="$x" -v y="$y" -v u="$u" -v v="$v" \
    'BEGIN { printf "%s %s 0 %s %s 0 %s %s 0 %s %s 0 %.9g %.9g 0\n", x, v, u, v, u, y, x, y, (x + u) / 2, (y + v) / 2 }')
  awk -v k="$KNOBS $MIDDLE" -v e="$expected" 'BEGIN { if (split(k, a, " ") != 15 || split(e, b, " ") != 15) exit 1;
    for (i = 1; i <= 15; i++) if ((a[i] - b[i]) ^ 2 > 4e-12) exit 1 }' ||
    ui_fail "$1: the knobs and the middle at '$KNOBS $MIDDLE', the box's corners and middle at '$expected'"
  echo "ok   $1"
}

# typed x y what: Lower left at X and Y typed into the open panel (Scale
# 0.5 typed first when a fourth argument says so); the drawing drawn
# there, 50 x 30 mm, and its handles placed.
typed() {
  ui_mark
  if [ -n "${4:-}" ]; then
    ui_step "scale 0.5"                    ui_type_in "Panel $PANEL input scale" "0.5"
  fi
  ui_step "lower left at X $1"             ui_type_in "Panel $PANEL input x" "$1"
  ui_step "lower left at Y $2"             ui_type_in "Panel $PANEL input y" "$2"
  ui_expect_new "Insert SVG preview: scale 0.5, lower left at ($1, $2), 50 x 30 mm, upper right at ($(($1 + 50)), $(($2 + 30)))" \
    "$3: drawn 50 x 30 mm where Lower left puts it"
  placed_now "$3"
}

# drag_middle dx dy what: the middle's square dragged by dx, dy window
# pixels; then Scale and the size as they were, Lower left moved by the
# sketch distance those pixels make on the box as it was on the screen
# (its corners' knobs, to the drag's step and three pixels), every knob
# moved by that change of Lower left along the box's edges in the design,
# and the square still at the middle.
drag_middle() {
  local before=$PREVIEW knobs=$KNOBS screen=$SCREEN step
  ui_mark
  ui_step "drag the middle's square by $1, $2 pixels" ui_drag_from "Manipulator $MIDDLE_KEY" \
    $(($1 * UI_SCALE)) $(($2 * UI_SCALE))
  ui_expect_new "Manipulator $MIDDLE_KEY dragged to " "$3: the middle's drag ended"
  step=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n "s/^Manipulator $PANEL x drag step \([-0-9.e+]*\) .*/\1/p" | tail -1)
  [ -n "$step" ] || ui_fail "$3: no drag step logged for the middle's square"
  placed_now "$3"
  awk -v now="$PREVIEW" -v was="$before" -v sc="$screen" -v k0="$knobs" -v k1="$KNOBS" -v m="$MIDDLE" \
    -v step="$step" -v dx="$1" -v dy="$2" 'BEGIN {
    split(now, a, " "); split(was, b, " "); split(sc, p, " "); split(k0, K, " "); split(k1, N, " "); split(m, M, " ");
    if (a[1] != b[1] || a[4] != b[4] || a[5] != b[5]) { print "Scale or the size changed: now " now ", before " was; exit 1 }
    w = b[4]; h = b[5];
    # On the screen: corner 0 at p1,p2, corner 2 at p3,p4, corner 3 at p5,p6.
    ax = p[3] - p[5]; ay = p[4] - p[6]; bx = p[1] - p[5]; by = p[2] - p[6];
    det = ax * by - ay * bx;
    if (det ^ 2 < 100) { print "the box is seen edge-on: " sc; exit 1 }
    du = w * (dx * by - dy * bx) / det; dv = h * (ax * dy - ay * dx) / det;
    la = sqrt(ax ^ 2 + ay ^ 2); lb = sqrt(bx ^ 2 + by ^ 2);
    px = w / la > h / lb ? w / la : h / lb;
    tol = step + 3 * px;
    mx = a[2] - b[2]; my = a[3] - b[3];
    if (mx ^ 2 + my ^ 2 < 1e-6) { print "Lower left did not move: " now; exit 1 }
    if ((mx - du) ^ 2 > tol ^ 2 || (my - dv) ^ 2 > tol ^ 2) {
      printf "Lower left moved by (%g, %g), the dragged pixels make (%g, %g) within %g\n", mx, my, du, dv, tol; exit 1 }
    # Every knob moved by mx along the bottom edge and my along the left one.
    for (i = 1; i <= 3; i++) t[i] = mx / w * (K[6 + i] - K[9 + i]) + my / h * (K[i] - K[9 + i]);
    for (c = 0; c < 4; c++) for (i = 1; i <= 3; i++)
      if ((N[3 * c + i] - K[3 * c + i] - t[i]) ^ 2 > 4e-10) {
        printf "corner %d moved by %g along axis %d, Lower left by %g\n", c, N[3 * c + i] - K[3 * c + i], i, t[i]; exit 1 }
    for (i = 1; i <= 3; i++) if ((M[i] - (N[i] + N[6 + i]) / 2) ^ 2 > 4e-10) {
      print "the middle'\''s square at " m ", not between the knobs " k1; exit 1 }
    printf "(%g, %g) mm, the pixels make (%.4f, %.4f) within %.4f\n", mx, my, du, dv, tol }' > "$WORK/moved" ||
    ui_fail "$3: $(cat "$WORK/moved")"
  echo "ok   $3: the drawing moved by $(cat "$WORK/moved"), the knobs at its corners"
}

# insert_svg where: Insert SVG through the search, the file typed, the
# panel open for "a new sketch" or "the edited sketch".
insert_svg() {
  ui_mark
  ui_step "Insert SVG (search)"            ui_command "Insert SVG"
  ui_type_path "Insert SVG" "$WORK/logo.svg"
  ui_focus_main
  ui_expect_new "into $1" "the panel, for $1"
}

# ok_into sketch: OK, and the drawing inserted where the panel drew it
# (the preview's Scale and Lower left), 50 x 30 mm, into the sketch.
ok_into() {
  local s x y
  read -r s x y _ <<< "$PREVIEW"
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Insert SVG: scale $s, lower left at ($x, $y), bands off" "inserted where the drag left the drawing"
  ui_expect_new "Inserted logo.svg into $1: " "inserted into $1"
  ui_expect_new ", 50 x 30 mm" "inserted 50 x 30 mm"
  ui_wait_idle
}

# edit sketch uid: the sketch opened from its timeline cell.
edit() {
  ui_double_click_expect "Timeline $1" "Editing sketch $2 ($1)" "editing $1"
}

finish_sketch() {
  ui_mark
  ui_step "finish the sketch"              ui_command "Finish Sketch"
  ui_expect_new "Sketch finished" "back in the model"
}

# nothing_to_undo what: Ctrl+Z undoes nothing (no "Undo: " logged).
nothing_to_undo() {
  ui_wait_idle
  ui_mark
  ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
  ui_sync
  ui_wait_idle
  ui_sync
  grep -q "^Undo: " < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "$1: something was undone: $(grep "^Undo: " "$UI_LOG" | tail -1)"
  echo "ok   $1"
}

# on_xy_plane layout [app arguments]: the XY plane of a new design.
on_xy_plane() {
  local layout=$1
  shift
  echo "=== XY of a new design, $layout"
  ui_start_app --no-native-dialogs "$@"
  insert_svg "a new sketch"
  typed 10 20 "$layout: typed" scale
  on_xy "$layout: the middle's square at (35, 35, 0), the knobs at the box's corners"
  drag_middle 60 -40 "$layout: dragged right and up"
  on_xy "$layout: the dragged drawing's knobs at its corners, the square at its middle"
  [ -n "$SHOT" ] && [ "$layout" = Docked ] && ui_capture "$SHOT"
  typed 10 20 "$layout: typed again"
  on_xy "$layout: typed again, the square back at (35, 35, 0) with the drawing"
  if [ "$layout" = Docked ]; then
    drag_middle -50 30 "$layout: dragged left and down"
    on_xy "$layout: the knobs at the dragged drawing's corners"
    ui_mark
    ui_step "cancel (Esc)"                 ui_key Escape
    ui_expect_new "Insert SVG cancelled: logo.svg not inserted" "$layout: cancelled"
    nothing_to_undo "$layout: Cancel left the new design as it was"
    insert_svg "a new sketch"
    typed 10 20 "$layout: placed again" scale
  fi
  drag_middle 40 30 "$layout: dragged right and down"
  on_xy "$layout: the knobs at the dragged drawing's corners"
  ok_into Sketch1
  if [ "$layout" = Docked ]; then
    echo "--- $layout: into the edited sketch"
    edit Sketch1 F1
    insert_svg "the edited sketch"
    typed 10 20 "$layout: in the edited sketch" scale
    on_xy "$layout: in the edited sketch the square at the box's middle"
    drag_middle -40 -30 "$layout: in the edited sketch dragged left and up"
    on_xy "$layout: in the edited sketch the knobs at the dragged drawing's corners"
    ok_into Sketch1
    ui_mark
    ui_step "undo (Ctrl+Z)"                ui_key ctrl+z
    ui_expect_new "Undo: Insert SVG into Sketch1" "$layout: one undo takes the edited sketch's insert back"
    ui_sync
    grep -q "^Sketch finished" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "the sketch closed with the undo"
    echo "ok   $layout: the sketch stays open"
  fi
  ui_wait_idle
  ui_mark
  ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
  ui_expect_new "Undo: Insert logo.svg" "$layout: one undo takes the new sketch's insert back"
  nothing_to_undo "$layout: the new sketch went with its drawing in one step"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_stop_app
}

ui_start_display

if ui_layout_part docked; then
  on_xy_plane Docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  on_xy_plane Floating --chrome=floating
fi

echo "=== A model face"
ui_start_app --no-native-dialogs --open "$WORK/plate.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F2.b0" "the plate shown"
# Where the top face is picked: the pick places come while an input takes
# faces.
ui_mark
ui_step "offset face (search)"             ui_command "Offset Face"
ui_expect_new "Pick face F2.b0/$TOP at " "where the top face is picked"
top=$(ui_pick_at "face F2.b0/$TOP") || ui_failed_within "$top"
ui_step "cancel it (Esc)"                  ui_key Escape
ui_wait_idle
ui_mark
ui_step "click the top face"               xdotool mousemove $top click 1
ui_expect_new "Selected: 1 face [face $TOP of F2.b0]" "the top face selected"
insert_svg "a new sketch"
typed 160 10 "the face" scale
box_shape "on the face a 50 x 30 mm box, the square at its middle"
drag_middle 40 -30 "on the face dragged"
awk -v k="$KNOBS $MIDDLE" 'BEGIN { split(k, a, " "); for (c = 0; c < 5; c++) if ((a[3 * c + 3] - 20) ^ 2 > 1e-11) exit 1 }' ||
  ui_fail "the knobs and the square are not on the top face (20 mm up): '$KNOBS $MIDDLE'"
echo "ok   the dragged drawing's knobs and square on the top face, 20 mm up"
box_shape "on the face the dragged box 50 x 30 mm, the square at its middle"
ok_into Sketch2
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

# on_plane1 what: the knobs and the square on Plane1 (through the Y axis,
# 30 degrees from XY): z = k x for one k, |k| = tan 30 degrees.
on_plane1() {
  awk -v k="$KNOBS $MIDDLE" 'BEGIN { split(k, a, " "); far = 0;
    for (c = 0; c < 5; c++) if (a[3 * c + 1] ^ 2 > far ^ 2) { far = a[3 * c + 1]; slope = a[3 * c + 3] / far }
    if (far ^ 2 < 1) exit 1;
    if ((slope ^ 2 - 1 / 3) ^ 2 > 1e-10) exit 1;
    for (c = 0; c < 5; c++) if ((a[3 * c + 3] - slope * a[3 * c + 1]) ^ 2 > 1e-9) exit 1 }' ||
    ui_fail "$1: the knobs and the square are not on Plane1: '$KNOBS $MIDDLE'"
  echo "ok   $1"
}

echo "=== A construction plane at an angle"
ui_start_app --no-native-dialogs --open "$WORK/plane.mitcad"
ui_mark
ui_step "click Plane1"                     ui_click_logged "Timeline Plane1"
ui_expect_new "Selected: 1 plane" "Plane1 selected"
insert_svg "a new sketch"
typed 10 20 "Plane1" scale
on_plane1 "the knobs and the square on Plane1"
box_shape "on Plane1 a 50 x 30 mm box, the square at its middle"
drag_middle 50 -30 "on Plane1 dragged"
on_plane1 "the dragged drawing's knobs and square on Plane1"
box_shape "on Plane1 the dragged box 50 x 30 mm, the square at its middle"
ok_into Sketch1
edit Sketch1 F2
insert_svg "the edited sketch"
typed 10 20 "Plane1's sketch edited" scale
on_plane1 "in the edited sketch the knobs and the square on Plane1"
drag_middle -40 30 "Plane1's sketch edited, dragged"
on_plane1 "in the edited sketch the dragged drawing on Plane1"
box_shape "in the edited sketch the dragged box 50 x 30 mm, the square at its middle"
ok_into Sketch1
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Insert SVG into Sketch1" "one undo takes the edited sketch's insert back"
finish_sketch
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

ui_finish "UI SVG placement middle handle"
