#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMake.cpp app/MainWindowContextMenu.cpp core/model-api/src/cut_sheets.rs
# check-all sources: core/model-commands/src/sheet/developed_face.rs core/model-drawing/src/developed_face.rs
# check-all sources: core/ffi-kernel/src/kernel/sheet.rs core/cpp/bridge/sheet.cpp geometry/src/sheet_develop.cpp tools/cli
# Export Face as DXF… of a cylinder's round face (mitcad#4131) through the
# real UI, on a design mitcad-cli makes: a cylinder 40 mm across and 30
# high (Body1, F1.b0, its round face F1:side0).
#   - The round face right-clicked: its context menu has Export Face as
#     DXF…; chosen, the file dialog, and the face laid flat is written:
#     one outer loop, no holes, 40 pi (the circumference) by 30 mm, its
#     outline four lines on CUT_OUTER.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-face-dxf-curved-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-face-dxf-curved.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/tube.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": {"type": "origin", "plane": "xy"},
    "center": [0, 0], "diameter": 40, "height": 30, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/tube.json" --save "$WORK/tube.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli cylinder"; }

ui_start_display
ui_start_app --open "$WORK/tube.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0" "the cylinder shown"

echo "--- The round face right-clicked and exported"
# The pick places of faces come when an input takes them.
ui_mark
ui_step "offset face (search)"             ui_command "Offset Face"
ui_expect_new "Pick places:" "where the faces are picked"
ui_step "cancel it (Esc)"                  ui_key Escape
side=$(ui_pick_at "face F1.b0/F1:side0") || ui_failed_within "$side"
top=$(ui_pick_at "face F1.b0/F1:top") || ui_failed_within "$top"
# The round face's pick place can lie at its seam's vertex on the bottom
# rim, where a click without a command picks the vertex: from there
# towards the top face's place until the pointer hovers the round face.
read -r sx sy <<< "$side"
read -r tx ty <<< "$top"
at=""
for share in 0 10 20 30 40 50; do
  x=$((sx + (tx - sx) * share / 100))
  y=$((sy + (ty - sy) * share / 100))
  ui_mark
  xdotool mousemove "$x" "$y"
  hover=""
  for _ in $(seq 1 15); do
    hover=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Idle hover: " | tail -1)
    [ -n "$hover" ] && break
    sleep 0.2
  done
  if [[ $hover == "Idle hover: face F1:side0 of F1.b0"* ]]; then
    at="$x $y"
    break
  fi
  echo "     at $x,$y: ${hover:-no hover logged}"
done
[ -n "$at" ] || ui_fail "the round face is not hovered between its pick place and the top's"
echo "ok   the round face hovered at ${at/ /,}"
ui_mark
ui_step "right-click the round face"       xdotool mousemove $at click 3
ui_expect_new "Context menu: " "its context menu"
grep -F "Context menu: " "$UI_LOG" | tail -1 | sed 's/…/.../g' | grep -qF "Export Face as DXF..." ||
  ui_fail "no Export Face as DXF… in the round face's context menu"
echo "ok   Export Face as DXF… in the round face's context menu"
ui_step "Export Face as DXF…"              ui_menu_choose "Export Face as DXF…"
ui_type_path "Export Face as DXF" "$WORK/tube.dxf"
ui_focus_main
ui_expect_new "Exported $WORK/tube.dxf: dxf face F1:side0 of Body1 laid flat, 1 outer and 0 inner loops, " \
  "the round face laid flat and written" 30
ui_expect_log "Selected: 1 face [face F1:side0 of F1.b0" "the round face selected by the right click"
[ -n "$SHOT" ] && ui_capture "$SHOT"

line=$(grep -F "Exported $WORK/tube.dxf: dxf face F1:side0" "$UI_LOG" | tail -1)
read -r width height <<< "$(sed -n 's/.* loops, \([0-9.e+-]*\) x \([0-9.e+-]*\) mm, in .*/\1 \2/p' <<< "$line")"
[ -n "$height" ] || ui_fail "no size logged: $line"
awk -v w="$width" -v h="$height" 'BEGIN {
  pi = atan2(0, -1)
  exit !((w - 40 * pi) ^ 2 < 1e-4 && (h - 30) ^ 2 < 1e-4) }' ||
  ui_fail "the face laid flat is $width x $height mm, not 40 pi x 30"
echo "ok   the face laid flat is $width x $height mm (40 pi x 30)"
[ -s "$WORK/tube.dxf" ] || ui_fail "no DXF written"
# The entities' types and layers (the values of the group codes 0 and 8,
# the file's lines in pairs of a code and its value): four LINEs on
# CUT_OUTER and nothing on CUT_INNER.
entities=$(tr -d '\r' < "$WORK/tube.dxf" | awk '
  NR % 2 == 1 { code = $0; gsub(/ /, "", code); next }
  code == "0" { kind = $0 }
  code == "8" && kind ~ /^(LINE|ARC|CIRCLE|SPLINE|LWPOLYLINE)$/ { print kind "@" $0 }' |
  sort | uniq -c | tr -s ' ' | sed 's/^ //')
[ "$entities" = "4 LINE@CUT_OUTER" ] || ui_fail "the DXF's entities are '$entities', not four lines on CUT_OUTER"
echo "ok   the DXF holds four lines on CUT_OUTER"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
ui_finish "UI face DXF curved"
