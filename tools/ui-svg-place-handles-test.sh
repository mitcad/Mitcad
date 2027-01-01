#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSvgPlace.cpp app/files/MainWindowFiles.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp core/sketch/src/svg.rs core/model-api/src/sketch.rs
# Insert SVG's placement panel (mitcad#5773, follow-up of mitcad#5709)
# through the real UI, with the test drawing of core/model/data/svg (100 x
# 60 mm) into a new sketch on XY of a new design, where a sketch point
# (u, v) is the design point (u, v, 0):
#   - A nonzero origin: Scale 0.5, Lower left at X 10 and Y 20 typed: drawn
#     50 x 30 mm from (10, 20) to (60, 50), each corner's handle's knob at
#     its corner of the box in the design.
#   - All four corners: the top left handle dragged out keeps the bottom
#     right corner, the bottom right one keeps the top left corner (the
#     other two: tools/ui-svg-test.sh and the drags after the zooms
#     below), with the aspect ratio kept; after each drag Scale 0.5 typed
#     draws the box 50 x 30 mm from the Lower left the drag left, the
#     knobs at its corners: typed values and drags agree.
#   - Zoom: a notch in at the box's middle, then two out: the knobs move
#     with the view as the box's corners do (the same scale about one
#     point for all four), their arrows keep their length on the screen,
#     and their places in the design stay the box's corners. A drag after
#     each zoom changes Scale by the model distance: the drag's pixels
#     along the arrow over the arrow's pixels from the opposite corner,
#     times the scale (to the drag's step and two pixels).
#   - OK inserts at the values the drags left. Then the drawing into the
#     edited sketch, where Flip Horizontal and Angle 90 keep its lower left
#     corner at Lower left at X and Y and its handles at its corners
#     (mitcad#8204): the top left one dragged keeps the drawing's bottom
#     right corner, the middle's square dragged moves it as it is oriented.
#     OK inserts it so, and one Undo takes that whole insert back
#     ("Insert SVG into Sketch1"); the next Undo is the new sketch's
#     insert ("Insert logo.svg"), whole: after it nothing is left to undo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-svg-place-handles-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
SOURCE="$(cd "$(dirname "$0")/.." && pwd)/core/model/data/svg/logo.svg"
WORK=$(mktemp -d /tmp/mitcad-ui-svg-place-handles.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
cp "$SOURCE" "$WORK/logo.svg"

PANEL="Insert SVG"

# preview: sets PREVIEW to the newest "Insert SVG preview: scale S, lower
# left at (X, Y), W x H mm, upper right at (U, V)" since the mark as
# "S X Y W H U V", waiting for one that differs from $1 (empty: any).
preview() {
  PREVIEW=""
  for _ in $(seq 1 30); do
    PREVIEW=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
      sed -n 's/^Insert SVG preview: scale \([-0-9.e+]*\), lower left at (\([-0-9.e+]*\), \([-0-9.e+]*\)), \([-0-9.e+]*\) x \([-0-9.e+]*\) mm, upper right at (\([-0-9.e+]*\), \([-0-9.e+]*\)).*$/\1 \2 \3 \4 \5 \6 \7/p' |
      tail -1)
    [ -n "$PREVIEW" ] && [ "$PREVIEW" != "$1" ] && return
    sleep 0.2
  done
  ui_fail "no new preview of the drawing since '$1'"
}

# settled: the preview and the handles as the panel holds them now, once
# the app has handled what came before.
settled() {
  ui_wait_idle
  ui_sync
  preview ""
}

# check what condition: an awk condition on the preview's numbers s x y w
# h u v (as PREVIEW has them) and the earlier preview's s0 x0 y0 w0 h0 u0 v0
# (BEFORE); fails with the description otherwise.
check() {
  awk -v now="$PREVIEW" -v was="$BEFORE" "BEGIN {
    split(now, a, \" \"); split(was, b, \" \");
    s = a[1]; x = a[2]; y = a[3]; w = a[4]; h = a[5]; u = a[6]; v = a[7];
    s0 = b[1]; x0 = b[2]; y0 = b[3]; w0 = b[4]; h0 = b[5]; u0 = b[6]; v0 = b[7];
    exit !($2) }" || ui_fail "$1: now '$PREVIEW', before '$BEFORE'"
  echo "ok   $1"
}

# world corner: "x y z" of the newest "Handle world Insert SVG
# scale.<corner>: origin …, knob x,y,z, color …" since the mark (the
# corner's handle's knob in the design).
world() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Handle world $PANEL scale.$1: origin " | tail -1 |
    sed -n 's/.*, knob \([-0-9.]*\),\([-0-9.]*\),\([-0-9.]*\), color .*/\1 \2 \3/p'
}

# corners_at what [turned]: each handle's knob, logged since the mark, at
# its corner of the box the preview gives (0 top left, 1 top right, 2 bottom
# right, 3 bottom left) in the design, to the log's six places. With
# "turned" the drawing is flipped once and turned a quarter: its own top left
# corner lies across the box from where it is otherwise, its bottom right too.
corners_at() {
  local c w expected s x y u v
  read -r s x y _ _ u v <<< "$PREVIEW"
  for c in 0 1 2 3; do
    ui_expect_new "Handle world $PANEL scale.$c: origin " "corner $c's handle placed"
    case $c in
      0) expected="$x $v 0" ;;
      1) expected="$u $v 0" ;;
      2) expected="$u $y 0" ;;
      *) expected="$x $y 0" ;;
    esac
    case "${2:-}$c" in
      turned0) expected="$u $y 0" ;;
      turned2) expected="$x $v 0" ;;
    esac
    w=$(world "$c")
    awk -v w="$w" -v e="$expected" 'BEGIN { if (split(w, a, " ") != 3) exit 1; split(e, b, " ");
      for (i = 1; i <= 3; i++) if ((a[i] - b[i]) ^ 2 > 4e-12) exit 1 }' ||
      ui_fail "$1: corner $c's knob at '$w', the box's corner at ($expected)"
  done
  echo "ok   $1"
}

# drag_along corner pixels: drags corner's arrow from its grab point along
# itself, towards its head, that many pixels of the screen.
drag_along() {
  local mx my hx hy dx dy
  read -r mx my <<< "$(ui_logged_at "Manipulator $PANEL scale.$1")"
  read -r hx hy <<< "$(ui_logged_at "Arrow head $PANEL scale.$1")"
  read -r dx dy <<< "$(awk -v x=$((hx - mx)) -v y=$((hy - my)) -v n="$2" \
    'BEGIN { l = sqrt(x * x + y * y); if (l < 1) l = 1; printf "%d %d\n", x / l * n, y / l * n }')"
  ui_drag_from "Manipulator $PANEL scale.$1" "$dx" "$dy"
}

# at text: "x y" of the newest "<text> at x,y" (window pixels).
at() {
  grep -F -- "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at \([-0-9]*\),\([-0-9]*\)$/\1 \2/p'
}

# screen_places: SCREEN, each corner's knob, arrow head and arrow start on
# the screen (window pixels; "kx ky hx hy sx sy" for corners 0 to 3), once
# two reads a sync apart agree.
screen_places() {
  local last="" c
  for _ in $(seq 1 20); do
    ui_wait_idle
    ui_sync
    SCREEN=""
    for c in 0 1 2 3; do
      SCREEN="$SCREEN $(at "Arrow knob $PANEL scale.$c") $(at "Arrow head $PANEL scale.$c")"
      SCREEN="$SCREEN $(at "Arrow start $PANEL scale.$c")"
    done
    SCREEN=$(echo $SCREEN)
    [ "$(wc -w <<< "$SCREEN")" -eq 24 ] && [ "$SCREEN" = "$last" ] && return
    last=$SCREEN
  done
  ui_fail "the handles' places on the screen did not settle: '$SCREEN'"
}

# zoomed what in|out: after a zoom, the knobs moved as the view's zoom
# moves the box's corners (one scale about one point, larger zoomed in,
# smaller out, within 5 pixels), and each arrow's knob-to-head length on
# the screen kept (within 3 pixels); SCREEN0 is before, SCREEN now.
zoomed() {
  awk -v now="$SCREEN" -v was="$SCREEN0" -v way="$2" 'BEGIN {
    split(now, a, " "); split(was, b, " ");
    # Corner c (0..3): knob at a[6c+1], a[6c+2], head at a[6c+3], a[6c+4].
    d0 = sqrt((b[1] - b[13]) ^ 2 + (b[2] - b[14]) ^ 2);
    d1 = sqrt((a[1] - a[13]) ^ 2 + (a[2] - a[14]) ^ 2);
    if (d0 < 20) { print "the box is too small on the screen: " d0; exit 1 }
    s = d1 / d0;
    if (way == "in" && s < 1.05) { print "not zoomed in: " s; exit 1 }
    if (way == "out" && s > 0.95) { print "not zoomed out: " s; exit 1 }
    for (c = 0; c < 4; c++) {
      k = 6 * c;
      ex = a[1] + s * (b[k + 1] - b[1]); ey = a[2] + s * (b[k + 2] - b[2]);
      if ((a[k + 1] - ex) ^ 2 + (a[k + 2] - ey) ^ 2 > 25) {
        print "corner " c ": knob at " a[k + 1] "," a[k + 2] ", the zoomed box corner at " ex "," ey; exit 1 }
      l0 = sqrt((b[k + 3] - b[k + 1]) ^ 2 + (b[k + 4] - b[k + 2]) ^ 2);
      l1 = sqrt((a[k + 3] - a[k + 1]) ^ 2 + (a[k + 4] - a[k + 2]) ^ 2);
      if ((l1 - l0) ^ 2 > 9) { print "corner " c ": arrow " l1 " pixels long, " l0 " before"; exit 1 }
    }
    printf "%.3f\n", s }' > "$WORK/zoomed" || ui_fail "$1: $(cat "$WORK/zoomed")"
  echo "ok   $1 (the view's scale $(cat "$WORK/zoomed"))"
}

# drag_by_model corner pixels: drags corner's arrow that many pixels along
# itself (from its start at the opposite corner through its knob), then
# checks the new Scale: s0 (1 + d / L), d the drag's pixels along the
# arrow, L the arrow's pixels from start to knob (a millimetre of the
# design is as long on the screen wherever the zoom is), to the drag's
# step and two pixels.
drag_by_model() {
  local corner=$1 kx ky sx sy dx dy step dragged
  screen_places
  read -r kx ky <<< "$(cut -d' ' -f$((6 * corner + 1))-$((6 * corner + 2)) <<< "$SCREEN")"
  read -r sx sy <<< "$(cut -d' ' -f$((6 * corner + 5))-$((6 * corner + 6)) <<< "$SCREEN")"
  read -r dx dy <<< "$(awk -v x=$((kx - sx)) -v y=$((ky - sy)) -v n="$2" \
    'BEGIN { l = sqrt(x * x + y * y); printf "%d %d\n", x / l * n, y / l * n }')"
  BEFORE=$PREVIEW
  ui_mark
  ui_step "drag corner $corner out $2 pixels" ui_drag_from "Manipulator $PANEL scale.$corner" \
    $((dx * UI_SCALE)) $((dy * UI_SCALE))
  ui_expect_new "Manipulator $PANEL scale dragged to " "the corner's drag ended"
  step=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n "s/^Manipulator $PANEL scale drag step \([-0-9.e+]*\) .*/\1/p" | tail -1)
  [ -n "$step" ] || ui_fail "no drag step logged"
  dragged=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n "s/^Manipulator $PANEL scale dragged to \([-0-9.e+]*\)$/\1/p" | tail -1)
  awk -v s0="${BEFORE%% *}" -v s="$dragged" -v step="$step" -v x=$((kx - sx)) -v y=$((ky - sy)) \
    -v dx="$dx" -v dy="$dy" 'BEGIN { l = sqrt(x * x + y * y); d = (dx * x + dy * y) / l;
      e = s0 * (1 + d / l); tol = step + 2 * s0 / l;
      printf "%.6f %.6f\n", e, tol; exit !((s - e) ^ 2 <= tol ^ 2) }' > "$WORK/expected" ||
    ui_fail "corner $corner dragged to Scale $dragged, the model distance gives $(cut -d' ' -f1 < "$WORK/expected") (within $(cut -d' ' -f2 < "$WORK/expected"))"
  echo "ok   Scale $dragged from $2 pixels: the model distance's $(cut -d' ' -f1 < "$WORK/expected")"
  settled
}

# handles_in_reach what key...: zooms out about the middle of the view's free
# room, a notch at a time, until each of these handles (scale.0, x+y) lies
# there with 70 pixels round it: the room for a drag of 60. A handle outside
# the window or under a card takes no press.
handles_in_reach() {
  local what=$1 n key hx hy out
  shift
  for n in 0 1 2 3 4 5 6 7 8 9 10; do
    out=""
    for key in "$@"; do
      read -r hx hy <<< "$(at "Manipulator $PANEL $key")"
      [ -n "$hy" ] || ui_fail "$what: no place logged for the handle $key"
      if ui_view_covered $((hx - 70)) $((hy - 70)) || ui_view_covered $((hx + 70)) $((hy + 70)); then
        out="$key at $hx,$hy"
      fi
    done
    if [ -z "$out" ]; then
      echo "ok   $what (after $n zoom notches)"
      return
    fi
    ui_mark
    ui_step "zoom out a notch"             xdotool mousemove $(UI_VIEW_FREE=1 ui_view_at 50 50) click 5
    ui_expect_new "Manipulator $PANEL $1 at " "the handles placed again"
    ui_wait_idle
    ui_sync
  done
  ui_fail "$what: still out of reach after the zooms: $out"
}

ui_start_display
ui_start_app --no-native-dialogs

echo "--- A nonzero origin, typed"
ui_mark
ui_step "Insert SVG (search)"              ui_command "Insert SVG"
ui_type_path "Insert SVG" "$WORK/logo.svg"
ui_focus_main
ui_expect_new "into a new sketch" "the panel, for a new sketch"
ui_expect_new "Insert SVG preview: scale 1, lower left at (0, 0), 100 x 60 mm, upper right at (100, 60)" \
  "drawn where it goes"
ui_step "scale 0.5"                        ui_type_in "Panel $PANEL input scale" "0.5"
ui_step "lower left at X 10"               ui_type_in "Panel $PANEL input x" "10"
ui_step "lower left at Y 20"               ui_type_in "Panel $PANEL input y" "20"
ui_expect_new "Insert SVG preview: scale 0.5, lower left at (10, 20), 50 x 30 mm, upper right at (60, 50)" \
  "50 x 30 mm from the typed lower left"
settled
corners_at "the knobs at the box's corners from (10, 20) to (60, 50)"

echo "--- All four corners: the top left and the bottom right"
BEFORE=$PREVIEW
ui_mark
ui_step "drag the top left corner out"     drag_along 0 60
ui_expect_new "Manipulator $PANEL scale dragged to " "the corner's drag ended"
settled
check "a larger scale, the bottom right kept, the aspect ratio kept" \
  "s > s0 * 1.05 && (u - u0) ^ 2 < 1e-12 && (y - y0) ^ 2 < 1e-12 && x < x0 && v > v0 && (w - 100 * s) ^ 2 < 1e-12 && (h - 60 * s) ^ 2 < 1e-12"
corners_at "the knobs at the dragged box's corners"
BEFORE=$PREVIEW
ui_mark
ui_step "scale 0.5 again"                  ui_type_in "Panel $PANEL input scale" "0.5"
settled
check "Scale 0.5 typed: 50 x 30 mm from the Lower left the drag left" \
  "s == 0.5 && (x - x0) ^ 2 < 1e-12 && (y - y0) ^ 2 < 1e-12 && (u - x0 - 50) ^ 2 < 1e-12 && (v - y0 - 30) ^ 2 < 1e-12 && w == 50 && h == 30"
corners_at "the knobs at the typed box's corners"
BEFORE=$PREVIEW
ui_mark
ui_step "drag the bottom right corner out" drag_along 2 60
ui_expect_new "Manipulator $PANEL scale dragged to " "the corner's drag ended"
settled
check "a larger scale, the top left kept, the aspect ratio kept" \
  "s > s0 * 1.05 && (x - x0) ^ 2 < 1e-12 && (v - v0) ^ 2 < 1e-12 && u > u0 && y < y0 && (w - 100 * s) ^ 2 < 1e-12 && (h - 60 * s) ^ 2 < 1e-12"
corners_at "the knobs at the dragged box's corners"
BEFORE=$PREVIEW
ui_mark
ui_step "scale 0.5 again"                  ui_type_in "Panel $PANEL input scale" "0.5"
settled
check "Scale 0.5 typed: 50 x 30 mm from the Lower left the drag left" \
  "s == 0.5 && (x - x0) ^ 2 < 1e-12 && (y - y0) ^ 2 < 1e-12 && (u - x0 - 50) ^ 2 < 1e-12 && (v - y0 - 30) ^ 2 < 1e-12 && w == 50 && h == 30"
corners_at "the knobs at the typed box's corners"

echo "--- Zoom in: the handles follow, a drag scales by the model distance"
screen_places
SCREEN0=$SCREEN
read -r k0x k0y _ _ _ _ _ _ _ _ _ _ k2x k2y _ <<< "$SCREEN0"
ui_mark
ui_step "zoom in a notch at the box"       xdotool mousemove $((X + (k0x + k2x) / 2 * UI_SCALE)) \
  $((Y + (k0y + k2y) / 2 * UI_SCALE)) click 4
ui_expect_new "Arrow knob $PANEL scale.0 at " "the handles placed again"
screen_places
zoomed "zoomed in: the knobs on the box's corners, the arrows as long" in
corners_at "the knobs' places in the design are the box's corners still"
drag_by_model 1 40
check "the bottom left kept" "(x - x0) ^ 2 < 1e-12 && (y - y0) ^ 2 < 1e-12 && s > s0"
corners_at "the knobs at the dragged box's corners"

echo "--- Zoom out: the handles follow, a drag scales by the model distance"
screen_places
SCREEN0=$SCREEN
read -r k0x k0y _ _ _ _ _ _ _ _ _ _ k2x k2y _ <<< "$SCREEN0"
ui_mark
ui_step "zoom out two notches at the box"  xdotool mousemove $((X + (k0x + k2x) / 2 * UI_SCALE)) \
  $((Y + (k0y + k2y) / 2 * UI_SCALE)) click --repeat 2 --delay 150 5
ui_expect_new "Arrow knob $PANEL scale.0 at " "the handles placed again"
screen_places
zoomed "zoomed out: the knobs on the box's corners, the arrows as long" out
corners_at "the knobs' places in the design are the box's corners still"
drag_by_model 3 40
check "the top right kept" "(u - u0) ^ 2 < 1e-12 && (v - v0) ^ 2 < 1e-12 && s > s0"
corners_at "the knobs at the dragged box's corners"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- OK: inserted where the panel drew it"
settled
read -r S X0 Y0 W H _ <<< "$PREVIEW"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Insert SVG: scale $S, lower left at ($X0, $Y0), bands off" "inserted with the values the drags left"
ui_expect_new "Inserted logo.svg into Sketch1: " "inserted into a new sketch"
ui_expect_new ", $W x $H mm" "inserted at the size the panel drew"

echo "--- One undo takes an insert back"
ui_step "double-click Sketch1"             ui_double_click_logged "Timeline Sketch1"
ui_expect_log "Editing sketch F1 (Sketch1)" "the sketch edited"
ui_mark
ui_step "Insert SVG (search)"              ui_command "Insert SVG"
ui_type_path "Insert SVG" "$WORK/logo.svg"
ui_focus_main
ui_expect_new "into the edited sketch" "the panel, for the edited sketch"
ui_step "scale 0.5"                        ui_type_in "Panel $PANEL input scale" "0.5"
ui_step "lower left at X 10"               ui_type_in "Panel $PANEL input x" "10"
ui_step "lower left at Y 20"               ui_type_in "Panel $PANEL input y" "20"
ui_expect_new "Insert SVG preview: scale 0.5, lower left at (10, 20), 50 x 30 mm, upper right at (60, 50)" \
  "drawn where the values put it in the edited sketch"
settled
corners_at "in the edited sketch the knobs at the box's corners"

echo "--- Flipped and turned: the lower left corner stays, the handles go along"
# Lower left at (20, 22): flipped left to right, then turned a quarter, the
# drawing lies left of and below it, 30 mm wide and 50 mm high, round the
# middle of the view the sketch opened in.
ui_step "lower left at X 20"               ui_type_in "Panel $PANEL input x" "20"
ui_step "lower left at Y 22"               ui_type_in "Panel $PANEL input y" "22"
ui_step "angle 90 deg"                     ui_type_in "Panel $PANEL input angle" "90 deg"
ui_wait_idle
ui_mark
ui_step "Flip Horizontal"                  ui_click_logged "Panel $PANEL input flip_x"
ui_expect_new "Insert SVG preview: scale 0.5, lower left at (20, 22), 50 x 30 mm, upper right at (-10, -28), angle 90, flip horizontal" \
  "flipped, then turned about the lower left corner"
settled
corners_at "the knobs at the oriented drawing's corners" turned
handles_in_reach "the corner's and the middle's handles in the open view" scale.0 x+y
BEFORE=$PREVIEW
ui_mark
ui_step "drag the top left corner out"     drag_along 0 60
ui_expect_new "Manipulator $PANEL scale dragged to " "the corner's drag ended"
settled
check "a larger scale, the drawing's bottom right corner kept" \
  "s > s0 * 1.05 && (x - x0) ^ 2 < 1e-12 && (v - v0) ^ 2 < 1e-12 && u < u0 && y > y0 && (x - u - 60 * s) ^ 2 < 1e-12 && (y - v - 100 * s) ^ 2 < 1e-12"
corners_at "the knobs at the dragged drawing's corners" turned
BEFORE=$PREVIEW
ui_mark
ui_step "drag the middle's square"         ui_drag_from "Manipulator $PANEL x+y" $((30 * UI_SCALE)) $((-20 * UI_SCALE))
ui_expect_new "Manipulator $PANEL x+y dragged to " "the square's drag ended"
settled
check "moved, the scale and the orientation as they were" \
  "s == s0 && (x - x0) ^ 2 + (y - y0) ^ 2 > 0.01 && (u - u0 - x + x0) ^ 2 < 1e-12 && (v - v0 - y + y0) ^ 2 < 1e-12"
corners_at "the knobs at the moved drawing's corners" turned
ui_mark
ui_step "scale 0.5 again"                  ui_type_in "Panel $PANEL input scale" "0.5"
settled
read -r S X0 Y0 _ <<< "$PREVIEW"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Insert SVG: scale $S, lower left at ($X0, $Y0), bands off, angle 90, flip horizontal" \
  "inserted with the orientation the panel drew"
ui_expect_new "Inserted logo.svg into Sketch1: " "inserted into the edited sketch"
ui_expect_new ", 50 x 30 mm" "50 x 30 mm"
ui_wait_idle
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Insert SVG into Sketch1" "one undo takes the edited sketch's insert back"
ui_sync
grep -q "^Sketch finished" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "the sketch closed with the first undo"
echo "ok   the sketch stays open"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Insert logo.svg" "the next undo is the new sketch's insert, not a part of the edit's"
ui_wait_idle
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_sync
ui_wait_idle
ui_sync
grep -q "^Undo: " < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "something was left to undo after the new sketch's insert: $(grep "^Undo: " "$UI_LOG" | tail -1)"
echo "ok   nothing left to undo: the new sketch went with its drawing in one step"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI SVG placement handles"
