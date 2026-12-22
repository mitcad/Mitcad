#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSvgPlace.cpp app/files/MainWindowFiles.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/MainWindowOrigin.cpp app/browser/SketchPlace.cpp core/model/src/document/image_references.rs
# check-all sources: core/model/src/features/sketch.rs core/sketch/src/svg.rs tools/cli
# Insert SVG's placement panel off the XY plane (mitcad#5773, follow-up of
# mitcad#5709) through the real UI, with the test drawing of
# core/model/data/svg (100 x 60 mm) at Scale 0.5 (50 x 30 mm), on designs
# mitcad-cli makes:
#   - A model face: a 120 x 80 x 20 plate (Sketch1 F1, Extrude1 F2, Body1
#     F2.b0), its top face selected: the panel draws the drawing and its
#     handles on the face (each corner's knob 20 mm up), a 50 x 30 mm
#     rectangle; OK makes Sketch2 on the face with it; Sketch2 edited and
#     the drawing placed again with the same values: the knobs where they
#     were drawn for the new sketch, so the frame the panel drew the new
#     sketch's drawing on is the frame the sketch got.
#   - A construction plane at an angle: Plane1 (F1) through the Y axis, 30
#     degrees from XY, selected: the knobs on the plane (z = ±x tan 30), a
#     50 x 30 mm rectangle; the same check with Sketch1 edited.
#   - An origin plane in an active sub-component: Part (O1), placed turned
#     a quarter clockwise about Z and 200 mm along Y, active: on its XY the
#     sketch point (u, v) is the design point (v, 200 - u, 0), so the box
#     from (10, 20) to (60, 50) has its corners at (50, 190, 0), (50, 140,
#     0), (20, 140, 0) and (20, 190, 0), in the new sketch and with Sketch1
#     edited.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-svg-place-planes-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
SOURCE="$(cd "$(dirname "$0")/.." && pwd)/core/model/data/svg/logo.svg"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-svg-place-planes.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
cp "$SOURCE" "$WORK/logo.svg"

PANEL="Insert SVG"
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
cat > "$WORK/part.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Part",
   "transform": {"translation": [0, 200, 0], "rotation": {"axis": [0, 0, 1], "angle": -1.5707963267948966}}},
  {"cmd": "activate_component", "component": "Part"}
]
EOF
for design in plate plane part; do
  "$CLI" run "$WORK/$design.json" --save "$WORK/$design.mitcad" > "$WORK/cli-$design.log" 2>&1 ||
    { cat "$WORK/cli-$design.log"; ui_fail "mitcad-cli $design"; }
done

# world corner: "x y z" of the newest "Handle world Insert SVG
# scale.<corner>: origin …, knob x,y,z, color …" since the mark (the
# corner's handle's knob in the design).
world() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Handle world $PANEL scale.$1: origin " | tail -1 |
    sed -n 's/.*, knob \([-0-9.]*\),\([-0-9.]*\),\([-0-9.]*\), color .*/\1 \2 \3/p'
}

# placed x y: Scale 0.5 and Lower left at X and Y typed into the open
# panel; once drawn there, KNOBS has the four corners' knobs in the design
# (0 top left, 1 top right, 2 bottom right, 3 bottom left; "x y z" each).
placed() {
  local c
  ui_mark
  ui_step "scale 0.5"                      ui_type_in "Panel $PANEL input scale" "0.5"
  ui_step "lower left at X $1"             ui_type_in "Panel $PANEL input x" "$1"
  ui_step "lower left at Y $2"             ui_type_in "Panel $PANEL input y" "$2"
  ui_expect_new "Insert SVG preview: scale 0.5, lower left at ($1, $2), 50 x 30 mm, upper right at ($(($1 + 50)), $(($2 + 30)))" \
    "drawn 50 x 30 mm where Lower left puts it"
  for c in 0 1 2 3; do
    ui_expect_new "Handle world $PANEL scale.$c: origin " "corner $c's handle placed"
  done
  ui_wait_idle
  ui_sync
  KNOBS=$(for c in 0 1 2 3; do world "$c"; done | tr '\n' ' ')
  KNOBS=$(echo $KNOBS)
  [ "$(wc -w <<< "$KNOBS")" -eq 12 ] || ui_fail "not all four knobs in the design logged: '$KNOBS'"
}

# box_shape what: the knobs make a 50 x 30 mm rectangle: the top edge 50
# mm, the left edge 30 mm at a right angle to it, the right edge as the
# left one.
box_shape() {
  awk -v k="$KNOBS" 'BEGIN { split(k, a, " ");
    for (i = 1; i <= 3; i++) { t[i] = a[3 + i] - a[i]; l[i] = a[i] - a[9 + i]; r[i] = a[3 + i] - a[6 + i] }
    top = sqrt(t[1] ^ 2 + t[2] ^ 2 + t[3] ^ 2); left = sqrt(l[1] ^ 2 + l[2] ^ 2 + l[3] ^ 2);
    dot = t[1] * l[1] + t[2] * l[2] + t[3] * l[3];
    same = (r[1] - l[1]) ^ 2 + (r[2] - l[2]) ^ 2 + (r[3] - l[3]) ^ 2;
    exit !((top - 50) ^ 2 < 1e-10 && (left - 30) ^ 2 < 1e-10 && dot ^ 2 < 1e-6 && same < 1e-10) }' ||
    ui_fail "$1: the knobs at '$KNOBS' are no 50 x 30 mm rectangle"
  echo "ok   $1"
}

# same_knobs what expected: the knobs at the expected twelve numbers, to
# the log's six places.
same_knobs() {
  awk -v k="$KNOBS" -v e="$2" 'BEGIN { if (split(k, a, " ") != 12 || split(e, b, " ") != 12) exit 1;
    for (i = 1; i <= 12; i++) if ((a[i] - b[i]) ^ 2 > 4e-12) exit 1 }' ||
    ui_fail "$1: the knobs at '$KNOBS', expected '$2'"
  echo "ok   $1"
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

# ok_into sketch: OK, and the drawing inserted 50 x 30 mm into the sketch.
ok_into() {
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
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

ui_start_display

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
placed 160 10
awk -v k="$KNOBS" 'BEGIN { split(k, a, " "); for (c = 0; c < 4; c++) if ((a[3 * c + 3] - 20) ^ 2 > 1e-11) exit 1 }' ||
  ui_fail "the knobs are not on the top face (20 mm up): '$KNOBS'"
echo "ok   the knobs on the top face, 20 mm up"
box_shape "the box on the face is 50 x 30 mm"
NEW=$KNOBS
[ -n "$SHOT" ] && ui_capture "$SHOT"
ok_into Sketch2
edit Sketch2 F3
insert_svg "the edited sketch"
placed 160 10
same_knobs "with Sketch2 edited the knobs where the new sketch's were drawn" "$NEW"
ok_into Sketch2
finish_sketch
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== A construction plane at an angle"
ui_start_app --no-native-dialogs --open "$WORK/plane.mitcad"
ui_mark
ui_step "click Plane1"                     ui_click_logged "Timeline Plane1"
ui_expect_new "Selected: 1 plane" "Plane1 selected"
insert_svg "a new sketch"
placed 10 20
# On the plane through the Y axis 30 degrees from XY: z = k x for one k,
# |k| = tan 30 degrees, at every corner.
awk -v k="$KNOBS" 'BEGIN { split(k, a, " "); far = 0;
  for (c = 0; c < 4; c++) if (a[3 * c + 1] ^ 2 > far ^ 2) { far = a[3 * c + 1]; slope = a[3 * c + 3] / far }
  if (far ^ 2 < 1) exit 1;
  if ((slope ^ 2 - 1 / 3) ^ 2 > 1e-10) exit 1;
  for (c = 0; c < 4; c++) if ((a[3 * c + 3] - slope * a[3 * c + 1]) ^ 2 > 1e-9) exit 1 }' ||
  ui_fail "the knobs are not on Plane1 (through the Y axis, 30 degrees from XY): '$KNOBS'"
echo "ok   the knobs on Plane1"
box_shape "the box on Plane1 is 50 x 30 mm"
NEW=$KNOBS
ok_into Sketch1
edit Sketch1 F2
insert_svg "the edited sketch"
placed 10 20
same_knobs "with Sketch1 edited the knobs where the new sketch's were drawn" "$NEW"
ok_into Sketch1
finish_sketch
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== An origin plane in an active sub-component"
ui_start_app --no-native-dialogs --open "$WORK/part.mitcad"
insert_svg "a new sketch"
placed 10 20
PART="50 190 0 50 140 0 20 140 0 20 190 0"
same_knobs "on Part's XY the knobs where Part's placement puts the box" "$PART"
ok_into Sketch1
edit Sketch1 F1
insert_svg "the edited sketch"
placed 10 20
same_knobs "with Sketch1 edited the knobs where the new sketch's were drawn" "$PART"
ok_into Sketch1
finish_sketch
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

ui_finish "UI SVG placement planes"
