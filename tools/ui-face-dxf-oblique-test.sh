#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMake.cpp app/MainWindowContextMenu.cpp app/framework/CommandSession.cpp
# check-all sources: geometry/src/sheet_develop.cpp core/model-api/src/cut_sheets.rs tools/cli
# Export Face as DXF… of an oblique cone's face (mitcad#4205) through the
# real UI, on a design mitcad-cli makes: a loft (Loft1 F4, Body1 F4.b0)
# from a circle 120 mm across about the origin on XY (Sketch1 F1) to one
# 60 mm across about (20, 0) on a plane 60 above XY (Plane1 F2, Sketch2
# F3): its side is an oblique cone (its apex at (40, 0, 120)), which the
# pick names another kind than a cone; and a ball 40 mm across about
# (180, 0) (Sphere1 F5, Body2 F5.b0). Plane1 is hidden: shown, it lies
# over the loft's side, and with no command the pointer hovers the plane
# there, not the side.
#   - The panel (the command run with nothing selected): its Face input
#     takes the loft's side (a pick place of its own); a click on the
#     ball's face is refused in words as curved two ways and nothing is
#     written; the side picked and Export: the side laid flat is written,
#     one outer loop on CUT_OUTER, nothing on CUT_INNER.
#   - The side right-clicked: its context menu has Export Face as DXF…;
#     chosen, the file dialog, and the side laid flat is written as from
#     the panel.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-face-dxf-oblique-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-face-dxf-oblique.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/oblique.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 120},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 60}}},
  {"cmd": "sketch.create", "plane": "F2"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [20, 0], "diameter": 60},
  {"cmd": "add_feature", "def": {"type": "loft", "sections": [
    {"type": "profile", "sketch": "F1", "region": "r{c1}"}, {"type": "profile", "sketch": "F3", "region": "r{c1}"}],
    "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "sphere", "plane": "xy", "center": [180, 0], "diameter": 40,
    "operation": "new_body"}},
  {"cmd": "set_feature_visible", "uid": "F2", "visible": false}
]
EOF
"$CLI" run "$WORK/oblique.json" --save "$WORK/oblique.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli oblique cone and ball"; }

# The entities' types and layers of a DXF (the values of the group codes 0
# and 8, the file's lines in pairs of a code and its value), counted.
entities_of() {
  tr -d '\r' < "$1" | awk '
    NR % 2 == 1 { code = $0; gsub(/ /, "", code); next }
    code == "0" { kind = $0 }
    code == "8" && kind ~ /^(LINE|ARC|CIRCLE|SPLINE|LWPOLYLINE|ELLIPSE)$/ { print kind "@" $0 }' |
    sort | uniq -c | tr -s ' ' | sed 's/^ //'
}

# The side laid flat in the file: something on CUT_OUTER, nothing on
# CUT_INNER.
check_laid_flat() {
  local entities
  [ -s "$1" ] || ui_fail "no DXF written from $2"
  entities=$(entities_of "$1")
  grep -q "@CUT_OUTER" <<< "$entities" || ui_fail "nothing on CUT_OUTER in the DXF from $2: '$entities'"
  grep -q "@CUT_INNER" <<< "$entities" && ui_fail "a hole on CUT_INNER in the DXF from $2: '$entities'"
  echo "ok   the DXF from $2 holds the side's outline on CUT_OUTER ($(tr '\n' ' ' <<< "$entities"))"
}

ui_start_display
ui_start_app --open "$WORK/oblique.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F4.b0" "the loft shown"
grep -F "Bodies shown: " "$UI_LOG" | tail -1 | grep -qF "F5.b0" || ui_fail "the ball not shown"
echo "ok   the ball shown"

echo "--- Where the faces are"
# The pick places of every face come when an input takes them all.
ui_mark
ui_step "offset face (search)"             ui_command "Offset Face"
ui_expect_new "Pick places:" "where the faces are picked"
side_line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Pick face F4.b0/F4:side" | tail -1)
[ -n "$side_line" ] || ui_fail "no pick place logged for the loft's side"
SIDE=$(sed -n 's|.*Pick face F4.b0/\(F4:side[^ ]*\) at .*|\1|p' <<< "$side_line")
[ -n "$SIDE" ] || ui_fail "the loft's side not named: $side_line"
echo "ok   the loft's side is $SIDE"
ball=$(ui_pick_at "face F5.b0/") || ui_failed_within "$ball"
ui_step "cancel it (Esc)"                  ui_key Escape

echo "--- The panel: the ball refused, the side written"
ui_mark
ui_step "Export Face as DXF"               ui_command "Export Face as DXF"
ui_expect_new "Export Face as DXF: no planar face selected, the panel opens" "nothing selected"
ui_expect_new "Command Export Face as DXF... started" "the panel opened"
ui_expect_new "Pick face F4.b0/$SIDE" "the Face input takes the oblique cone's side"
ui_mark
ui_step "click the ball"                   xdotool mousemove $ball click 1
ui_expect_new "of F5.b0 not taken: This face is curved two ways and cannot be laid flat" \
  "the ball's face refused as curved two ways"
grep -q "^Exported " "$UI_LOG" && ui_fail "a file written for the ball's face"
ls "$WORK"/*.dxf > /dev/null 2>&1 && ui_fail "a DXF written for the ball's face"
echo "ok   nothing written for the ball's face"
ui_mark
ui_step "click the side"                   ui_click_pick "face F4.b0/$SIDE"
ui_expect_new "Export Face as DXF... Face: 1 face" "the side picked"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_step "Export (Enter)"                   ui_key Return
ui_type_path "Export Face as DXF" "$WORK/panel.dxf"
ui_focus_main
ui_expect_new "Exported $WORK/panel.dxf: dxf face $SIDE of Body1 laid flat, 1 outer and 0 inner loops, " \
  "the side laid flat and written from the panel" 30
ui_expect_new "Done Export Face as DXF..." "the panel closed"
check_laid_flat "$WORK/panel.dxf" "the panel"

echo "--- The side right-clicked"
# Around the side's pick place until the pointer hovers it (the place may
# lie at its seam's edge, where a click without a command picks the edge).
read -r sx sy <<< "$(ui_pick_at "face F4.b0/$SIDE")"
at=""
for offset in "0 0" "10 0" "-10 0" "0 10" "0 -10" "20 0" "-20 0" "0 20" "0 -20"; do
  read -r dx dy <<< "$offset"
  x=$((sx + dx * UI_SCALE))
  y=$((sy + dy * UI_SCALE))
  ui_mark
  xdotool mousemove "$x" "$y"
  hover=""
  for _ in $(seq 1 15); do
    hover=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Idle hover: " | tail -1)
    [ -n "$hover" ] && break
    sleep 0.2
  done
  if [[ $hover == "Idle hover: face $SIDE of F4.b0"* ]]; then
    at="$x $y"
    break
  fi
  echo "     at $x,$y: ${hover:-no hover logged}"
done
[ -n "$at" ] || ui_fail "the loft's side is not hovered about its pick place"
echo "ok   the side hovered at ${at/ /,}"
ui_mark
ui_step "right-click the side"             xdotool mousemove $at click 3
ui_expect_new "Context menu: " "its context menu"
grep -F "Context menu: " "$UI_LOG" | tail -1 | sed 's/…/.../g' | grep -qF "Export Face as DXF..." ||
  ui_fail "no Export Face as DXF… in the oblique cone's context menu"
echo "ok   Export Face as DXF… in the oblique cone's context menu"
ui_step "Export Face as DXF…"              ui_menu_choose "Export Face as DXF…"
ui_type_path "Export Face as DXF" "$WORK/menu.dxf"
ui_focus_main
ui_expect_new "Exported $WORK/menu.dxf: dxf face $SIDE of Body1 laid flat, 1 outer and 0 inner loops, " \
  "the side laid flat and written from its context menu" 30
ui_expect_log "Selected: 1 face [face $SIDE of F4.b0" "the side selected by the right click"
check_laid_flat "$WORK/menu.dxf" "the context menu"
# The same face laid flat the same way: the same sizes logged.
size_of() { grep -F "Exported $1: dxf face" "$UI_LOG" | tail -1 | sed -n 's/.* loops, \(.*\) mm, in .*/\1/p'; }
[ "$(size_of "$WORK/panel.dxf")" = "$(size_of "$WORK/menu.dxf")" ] ||
  ui_fail "the panel's and the menu's files differ in size: $(size_of "$WORK/panel.dxf") / $(size_of "$WORK/menu.dxf")"
echo "ok   both files $(size_of "$WORK/menu.dxf") mm"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
ui_finish "UI face DXF oblique"
