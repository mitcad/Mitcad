#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/framework core/model core/model-leaves core/model-commands core/model-cam core/sketch core/model-api/src/sketch.rs
# Insert SVG (mitcad#473) through the real UI: the test drawing of
# core/model/data/svg (100 x 60 mm: a square ring and a disc with holes, a
# stroked line, a text) into a new sketch, its stroke as a band; the filled
# regions come selected, and Extrude makes them solids with their holes.
# Then the same drawing into the edited sketch, placed by its panel
# (mitcad#5709, GitHub mitcad/Mitcad#1784):
#   - Scale 0.5 typed: drawn 50 x 30 mm where it goes, nothing inserted yet.
#   - Lower left at Y 20 typed: drawn there (the handles stay in view).
#   - The top right corner's handle dragged outward: Scale follows, the
#     lower left (the opposite corner) stays at (0, 20), the drawing keeps
#     its aspect ratio.
#   - The bottom left corner's handle dragged outward: the upper right
#     stays, Lower left at X and Y follow.
#   - OK (Enter): inserted where the panel drew it, at that size.
#   - Insert SVG again in a new sketch and Esc: nothing inserted, no sketch
#     made.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-svg-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
SOURCE="$(cd "$(dirname "$0")/.." && pwd)/core/model/data/svg/logo.svg"
WORK=$(mktemp -d /tmp/mitcad-ui-svg.XXXXXX)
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
      sed -n 's/^Insert SVG preview: scale \([-0-9.e+]*\), lower left at (\([-0-9.e+]*\), \([-0-9.e+]*\)), \([-0-9.e+]*\) x \([-0-9.e+]*\) mm, upper right at (\([-0-9.e+]*\), \([-0-9.e+]*\))$/\1 \2 \3 \4 \5 \6 \7/p' |
      tail -1)
    [ -n "$PREVIEW" ] && [ "$PREVIEW" != "$1" ] && return
    sleep 0.2
  done
  ui_fail "no new preview of the drawing since '$1'"
}

# drag_along key pixels: drags arrow <key> from its knob along itself,
# towards its head, that many pixels of the screen.
drag_along() {
  local mx my hx hy dx dy
  read -r mx my <<< "$(ui_logged_at "Manipulator $PANEL $1")"
  read -r hx hy <<< "$(ui_logged_at "Arrow head $PANEL $1")"
  read -r dx dy <<< "$(awk -v x=$((hx - mx)) -v y=$((hy - my)) -v n="$2" \
    'BEGIN { l = sqrt(x * x + y * y); if (l < 1) l = 1; printf "%d %d\n", x / l * n, y / l * n }')"
  ui_drag_from "Manipulator $PANEL $1" "$dx" "$dy"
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

ui_start_display
ui_start_app --no-native-dialogs

echo "--- Insert SVG into a new sketch"
ui_mark
ui_step "Insert SVG (search)"              ui_command "Insert SVG"
ui_type_path "Insert SVG" "$WORK/logo.svg"
ui_focus_main
ui_expect_new "Insert SVG panel opened: 100 x 60 mm, 2 filled, 1 stroked, 1 texts, 6 preview lines, into a new sketch" \
  "the drawing's size and contents"
ui_expect_new "Insert SVG preview: scale 1, lower left at (0, 0), 100 x 60 mm, upper right at (100, 60)" \
  "drawn where it goes"
for corner in 0 1 2 3; do
  ui_expect_new "Manipulator $PANEL scale.$corner at " "a handle at corner $corner"
done
ui_step "stroke bands"                     ui_click_logged "Panel $PANEL input bands"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Insert SVG: scale 1, lower left at (0, 0), bands on" "the choices"
ui_expect_new "Inserted logo.svg into Sketch1: " "inserted"
ui_expect_new ", 3 filled, 1 bands" "the ring, the disc and the band are filled"
ui_expect_new "Selected: 3 profiles" "the filled regions are selected"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- Extrude the filled regions"
ui_mark
ui_step "extrude (E)"                      ui_key e
ui_expect_new "Extrude Profiles: 3 profiles" "Extrude takes the selection"
ui_step "distance 2"                       ui_type_in "Panel Extrude input distance" "2"
ui_expect_log "Preview Extrude: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
# A body each: the ring (40^2 - 20^2) 2, the band 90 x 4 x 2 and the disc
# pi (15^2 - 7.5^2) 2, with their holes.
ui_expect_volume "New body Body1 (F2.b0): volume \([0-9.]*\) mm3" 2400 "the ring keeps its hole" 1e-5
ui_expect_volume "New body Body2 (F2.b1): volume \([0-9.]*\) mm3" 720 "the band is 4 mm wide" 1e-5
ui_expect_volume "New body Body3 (F2.b2): volume \([0-9.]*\) mm3" 1060.287560 "the disc keeps its hole" 1e-5
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- Into the edited sketch, placed by its corners"
ui_step "double-click Sketch1"             ui_double_click_logged "Timeline Sketch1"
ui_expect_log "Editing sketch F1 (Sketch1)" "the sketch edited"
ui_mark
ui_step "Insert SVG (search)"              ui_command "Insert SVG"
ui_type_path "Insert SVG" "$WORK/logo.svg"
ui_focus_main
ui_expect_new "into the edited sketch" "the panel, for the edited sketch"
ui_step "scale 0.5"                        ui_type_in "Panel $PANEL input scale" "0.5"
ui_expect_new "Insert SVG preview: scale 0.5, lower left at (0, 0), 50 x 30 mm, upper right at (50, 30)" \
  "half the scale is drawn half the size"
ui_step "lower left at Y 20"               ui_type_in "Panel $PANEL input y" "20"
ui_expect_new "Insert SVG preview: scale 0.5, lower left at (0, 20), 50 x 30 mm, upper right at (50, 50)" \
  "drawn where Lower left puts it"
grep -qF "Inserted logo.svg into" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "inserted before OK"
preview ""
BEFORE=$PREVIEW
ui_mark
ui_step "drag the top right corner out"    drag_along scale.1 60
ui_expect_new "Manipulator $PANEL scale dragged to " "the corner's drag ended"
preview "$BEFORE"
check "a larger scale, the lower left kept, the aspect ratio kept" \
  "s > s0 * 1.05 && x == x0 && y == y0 && (w / h - 5 / 3) ^ 2 < 1e-12 && (w - 100 * s) ^ 2 < 1e-12"
BEFORE=$PREVIEW
ui_mark
ui_step "drag the bottom left corner out"  drag_along scale.3 60
ui_expect_new "Manipulator $PANEL scale dragged to " "the corner's drag ended"
preview "$BEFORE"
check "a larger scale, the upper right kept, Lower left followed" \
  "s > s0 * 1.05 && (u - u0) ^ 2 < 1e-12 && (v - v0) ^ 2 < 1e-12 && x < x0 && y < y0 && (w - 100 * s) ^ 2 < 1e-12"
# The values as the panel holds them now (its fields' texts read back).
ui_sync
preview ""
read -r S X Y W H _ <<< "$PREVIEW"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Insert SVG: scale $S, lower left at ($X, $Y), bands off" "inserted with the values the drag left"
ui_expect_new "Inserted logo.svg into Sketch1: " "inserted into the edited sketch"
# The drawing lies over the first one here (Lower left at Y 20 keeps the
# handles in view), so the sketch's filled regions are those of both
# drawings together; their number is not this drawing's own.
ui_expect_new ", 1 texts, " "the text came in"
ui_expect_new ", 0 warnings, " "no warnings"
ui_expect_new " filled, 0 bands, " "without bands the stroke is a line"
ui_expect_new ", $W x $H mm" "inserted at the size the panel drew"

echo "--- Cancelled: nothing inserted"
ui_mark
ui_step "finish the sketch"                ui_command "Finish Sketch"
ui_expect_new "Sketch finished" "back in the model"
ui_mark
ui_step "Insert SVG (search)"              ui_command "Insert SVG"
ui_type_path "Insert SVG" "$WORK/logo.svg"
ui_focus_main
ui_expect_new "into a new sketch" "the panel, for a new sketch"
ui_expect_new "Panel $PANEL name: Sketch2" "the name the new sketch would get, in the title row"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Insert SVG cancelled: logo.svg not inserted" "cancelled"
ui_sync
grep -qF "Inserted logo.svg into" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "inserted though cancelled"
# A panel may log the name it would give the new sketch: that makes none.
grep -q "Sketch2" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -v "^Panel Insert SVG name: ") &&
  ui_fail "a sketch was made though cancelled"
echo "ok   nothing inserted, no sketch made"

ui_finish "UI SVG test"
