#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/sketch/SketchController.cpp app/MainWindow.cpp
# check-all sources: app/view/ViewController.cpp tools/cli
# The view glides into a sketch as the other camera moves do (mitcad#4293,
# GitHub #1441), under Preferences › Navigation › Smooth view transitions:
#   - A 30 mm cube whose top edge at x 30 is bevelled (the bevel's normal
#     (1, 0, 1) / sqrt(2)), seen from the isometric view. Create Sketch on
#     the bevel with Smooth view transitions on: the view glides to the
#     sketch's ("Sketch view glide started", then "Sketch view glide
#     ended: n frame(s) between the views" with frames between the views).
#   - Isometric View, then the Sketch Palette's Look At: it glides back to
#     the same side.
#   - Isometric View, Look At again and a wheel notch over the view while
#     it glides: the glide ends at its end ("ended at its end by input"),
#     the camera looking along the sketch's view.
#   - The same Create Sketch with Smooth view transitions off: no glide,
#     the view jumps to the same end camera, and logs the same "Sketch plane
#     seen from", "Sketch plane centred on" (the origin's place against the
#     free area's centre) and "Sketch view along" lines and the same camera
#     at rest as with it on.
# The glide plays at a tenth of its speed (MITCAD_TEST_SKETCH_GLIDE_PERCENT,
# 4 s): long enough on a busy machine to show frames between the views and
# to take the wheel notch on its way.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-enter-glide-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's data folder, which ui_cleanup removes.
WORK=$UI_DATA/sketch-enter-glide
mkdir -p "$WORK"
export MITCAD_TEST_SKETCH_GLIDE_PERCENT=10

BEVEL='F2:chamfer(E{F1:side1|F1:top})'

cat > "$WORK/bevel.json" << 'EOF'
[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
   "length": 30, "width": 30, "height": 30, "operation": "new_body"}},
 {"cmd": "add_feature", "def": {"type": "chamfer", "body": "F1.b0", "edges": ["E{F1:side1|F1:top}"],
   "size": {"type": "equal_distance", "distance": 20}}}]
EOF
"$CLI" run "$WORK/bevel.json" --save "$WORK/bevel.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since_mark PATTERN: the last line since the mark that has PATTERN (grep -o
# of an extended regex), empty when none.
since_mark() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -oE "$1" | tail -1
}

# glide_frames: the frames between the views of the last "Sketch view glide
# ended: n frame(s) between the views" since the mark, empty when none.
glide_frames() {
  since_mark 'Sketch view glide ended: [0-9]+ frame' | sed -E 's/.*ended: ([0-9]+) frame/\1/'
}

# offset_of "Sketch plane centred on ..." line: the sketch origin's place
# less the free area's centre, "dx dy".
offset_of() {
  awk -v line="$1" 'BEGIN {
    origin = line; sub(/.*origin at /, "", origin); sub(/;.*/, "", origin); split(origin, o, ",")
    free = line; sub(/.*free area centre at /, "", free); split(free, f, ",")
    printf "%.2f %.2f\n", o[1] - f[1], o[2] - f[2] }'
}

# palette_to_look_at: the mouse wheel down over the Sketch Palette, a notch
# at a time, until Look At is in sight (as tools/ui-sketch-view-test.sh).
palette_to_look_at() {
  local at last
  at=$(ui_logged_at "Palette paletteConstruction")
  for _ in $(seq 1 15); do
    ui_sync
    last=$(grep -E "^Palette Look At (at |out of sight)" "$UI_LOG" | tail -1)
    [[ $last == "Palette Look At at "* ]] && return 0
    xdotool mousemove $at click 5
    sleep 0.2
  done
  ui_fail "the palette's Look At did not come into sight"
}

# enter_on_bevel what: the design opened, the isometric view fitted, Create
# Sketch on the bevel; SEEN, CENTRED, ALONG and CAMERA the end's lines.
enter_on_bevel() {
  ui_start_app --open "$WORK/bevel.mitcad"
  ui_expect_log "Opened $WORK/bevel.mitcad" "$1: the bevelled cube opened"
  ui_step "$1: isometric view (search)"  ui_command "Isometric View"
  ui_step "$1: fit (F6)"                 ui_key F6
  ui_sync
  ui_mark
  ui_step "$1: create sketch (search)"   ui_command "Create Sketch"
  ui_expect_new "Pick face F1.b0/$BEVEL at" "$1: the bevel can be picked"
  ui_mark
  ui_step "$1: pick the bevel"           ui_click_pick "face F1.b0/$BEVEL"
  ui_expect_new "Sketch started on " "$1: a sketch on the bevel"
  ui_expect_new "Sketch view along" "$1: the sketch's view logged"
  ui_expect_new "Camera direction" "$1: the camera at rest" 10
  ui_sync
  SEEN=$(since_mark 'Sketch plane seen from .*')
  CENTRED=$(since_mark 'Sketch plane centred on .*')
  ALONG=$(since_mark 'Sketch view along .*')
  CAMERA=$(since_mark 'Camera direction .*')
  [[ $SEEN == *"(along -0.707 0 -0.707)" ]] ||
    ui_fail "$1: the sketch is not seen against the bevel's normal: '$SEEN'"
  echo "ok   $1: $SEEN; $ALONG; $CAMERA"
}

ui_start_display

echo "--- Smooth view transitions on (the default)"
enter_on_bevel "on"
grep -q "^Sketch view glide started$" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") ||
  ui_fail "on: the view did not glide into the sketch"
frames=$(glide_frames)
[ -n "$frames" ] || ui_fail "on: the glide did not end on its own: '$(since_mark 'Sketch view glide .*')'"
[ "$frames" -ge 2 ] || ui_fail "on: only $frames frame(s) between the views"
echo "ok   on: the view glided into the sketch over $frames frame(s) between the views"
on_seen=$SEEN
on_centred=$CENTRED
on_along=$ALONG
on_camera=$CAMERA

echo "--- Look At glides back"
ui_mark
ui_step "isometric view (search)"        ui_command "Isometric View"
ui_expect_new "Camera direction" "the view turned away" 8
ui_expect_log "Palette Look At " "the palette's Look At is laid out"
ui_step "palette scrolled to Look At (wheel)" palette_to_look_at
ui_mark
ui_step "Look At (palette)"              ui_click_logged "Palette Look At"
ui_expect_new "Sketch view glide started" "Look At glides"
ui_expect_new "Camera direction" "the camera at rest after Look At" 10
ui_sync
frames=$(glide_frames)
[ -n "$frames" ] && [ "$frames" -ge 2 ] ||
  ui_fail "Look At did not glide back on its own: '$(since_mark 'Sketch view glide .*')'"
[ "$(since_mark 'Sketch plane seen from .*')" = "$on_seen" ] ||
  ui_fail "Look At is not seen as on entering: '$(since_mark 'Sketch plane seen from .*')', '$on_seen'"
[ "$(since_mark 'Camera direction .*')" = "$on_camera" ] ||
  ui_fail "the camera after Look At is not the sketch's: '$(since_mark 'Camera direction .*')', '$on_camera'"
echo "ok   Look At glided back over $frames frame(s) between the views"

echo "--- A wheel notch while it glides ends the glide at its end"
ui_mark
ui_step "isometric view (search)"        ui_command "Isometric View"
ui_expect_new "Camera direction" "the view turned away again" 8
ui_step "palette scrolled to Look At (wheel)" palette_to_look_at
ui_mark
# Not ui_step: its sync would wait for the glide's end.
ui_click_logged "Palette Look At"
ui_expect_new "Sketch view glide started" "Look At glides again"
read -r fx fy <<< "$(sed -E 's/.*free area centre at ([0-9.]+),([0-9.]+).*/\1 \2/' <<< "$on_centred")"
xdotool mousemove $((X + ${fx%.*} * UI_SCALE)) $((Y + ${fy%.*} * UI_SCALE)) click 4
ui_expect_new "Sketch view glide ended at its end by input" "the wheel notch ended the glide at its end" 8
ui_expect_new "Camera direction" "the camera at rest after the notch" 10
ui_sync
[ "$(since_mark 'Camera direction .*')" = "$on_camera" ] ||
  ui_fail "the camera after the notch does not look along the sketch's view: '$(since_mark 'Camera direction .*')', '$on_camera'"
echo "ok   the notch zoomed the sketch's view"
ui_crashed && ui_fail "the application crashed"
ui_stop_app

echo "--- Smooth view transitions off"
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
enter_on_bevel "off"
grep -q "Sketch view glide" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "off: the view glided: '$(since_mark 'Sketch view glide .*')'"
echo "ok   off: the view jumped into the sketch"
[ "$SEEN" = "$on_seen" ] || ui_fail "the sketch is seen otherwise: on '$on_seen', off '$SEEN'"
[ "$ALONG" = "$on_along" ] || ui_fail "the sketch's view differs: on '$on_along', off '$ALONG'"
[ "$CAMERA" = "$on_camera" ] || ui_fail "the camera at rest differs: on '$on_camera', off '$CAMERA'"
[ "${CENTRED%%:*}" = "${on_centred%%:*}" ] ||
  ui_fail "the sketch is centred otherwise: on '$on_centred', off '$CENTRED'"
read -r ox oy <<< "$(offset_of "$on_centred")"
read -r px py <<< "$(offset_of "$CENTRED")"
awk -v a="$ox" -v b="$oy" -v c="$px" -v d="$py" 'BEGIN { exit !((a - c) ^ 2 + (b - d) ^ 2 <= 1.0) }' ||
  ui_fail "the sketch's origin is elsewhere against the free area: on '$on_centred', off '$CENTRED'"
echo "ok   the same end with and without the glide ($SEEN; $CENTRED)"
ui_crashed && ui_fail "the application crashed"

ui_finish "UI sketch view glide"
