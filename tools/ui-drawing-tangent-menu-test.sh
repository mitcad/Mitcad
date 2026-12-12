#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs tools/cli
# The drawing Dimension tool's right-click menu over an arc: Center, Tangent
# Near and Tangent Far (mitcad#4285, GitHub mitcad/Mitcad#1402), through the
# real UI, on a plate that mitcad-cli makes: 100 x 60 x 10, its four
# vertical edges rounded by 10; a drawing of it with its top view at 1:1, the
# plate's middle (50, 30) at (200, 150) on the sheet:
#   1. Dimension (Auto), nothing picked: a right click over the top right
#      rounding's arc (its centre (90, 50)) opens the menu, Tangent Near and
#      Tangent Far disabled (no other pick to take them against); Esc closes
#      it and the tool stays.
#   2. The plate's bottom side picked; a right click over the arc, Tangent
#      Far: its far tangent point from the side is picked ("Tangent far
#      point of ..."); placed beside them, the dimension writes 60 (the
#      plate's whole height, square to the side). Again with Tangent Near:
#      the arc (a quarter turn) does not reach its near side (90, 40), so its
#      end nearest it, (100, 50): 50.
#   3. A right click on the sheet away from any arc is still the tool's Esc:
#      with nothing picked, it ends the tool, and opens no menu.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-tangent-menu-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-drawing-tangent-menu.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
FILE=$WORK/plate.mitcad

cat > "$WORK/plate.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}", "E{F2:side(c2[c1,c3])|F2:side(c3[c2,c4])}",
              "E{F2:side(c3[c2,c4])|F2:side(c4[c3,c1])}", "E{F2:side(c4[c3,c1])|F2:side(c1[c4,c2])}"],
    "radius": 10}},
  {"expect": {"feature": "F2", "status": "ok"}},
  {"expect": {"feature": "F3", "status": "ok"}},
  {"cmd": "add_drawing", "size": "A3"},
  {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
    "at": [200, 150], "scale": "1:1"}
]
EOF
"$CLI" run "$WORK/plate.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# sheet_at x y: the screen position of a sheet point (mm), from the logged
# "Drawing sheet view x0,y0 x1,y1 x2,y2" (sheet points (0, 0), (100, 0),
# (0, 100)); as tools/ui-drawing-hover-body-test.sh.
sheet_at() {
  local view
  view=$(grep -o "Drawing sheet view [-0-9,]* [-0-9,]* [-0-9,]*" "$UI_LOG" | tail -1)
  [ -n "$view" ] || ui_fail "the app did not log the drawing's sheet"
  awk -v view="$view" -v x="$1" -v y="$2" -v wx="$X" -v wy="$Y" -v s="$UI_SCALE" 'BEGIN {
    split(view, part, " "); split(part[4], o, ","); split(part[5], a, ","); split(part[6], b, ",")
    px = o[1] + (a[1] - o[1]) * x / 100 + (b[1] - o[1]) * y / 100
    py = o[2] + (a[2] - o[2]) * x / 100 + (b[2] - o[2]) * y / 100
    printf "%d %d\n", wx + px * s + 0.5, wy + py * s + 0.5 }'
}
# plate_at x y: the sheet point of the plate's point (x, y) in its top view.
plate_at() { awk -v x="$1" -v y="$2" 'BEGIN { printf "%.2f %.2f\n", 200 + (x - 50), 150 + (y - 30) }'; }
plate_click() { ui_sync; xdotool mousemove $(sheet_at $(plate_at "$1" "$2")) click "${3:-1}"; ui_sync; }
plate_hover() { ui_sync; xdotool mousemove $(sheet_at $(plate_at "$1" "$2")); ui_sync; }
# The top right rounding's arc, half way round: centre (90, 50), radius 10.
ARC_X=97.07
ARC_Y=57.07

no_refusal() {
  grep -q "Drawing command refused\|Drawing tool menu refused" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "a drawing command or the menu's pick was refused"
  return 0
}

# newest "text" "description": waits for a line with the text since the
# mark and prints the newest one's rest after the text.
newest() {
  local line
  for _ in $(seq 1 50); do
    ui_wait_idle
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "$1" | tail -n 1)
    if [ -n "$line" ]; then
      echo "${line#*"$1"}"
      return 0
    fi
    sleep 0.1
  done
  ui_fail "$2: no '$1' in the log since the mark"
}

# tangent_dimension "Tangent Near|Tangent Far" near|far value: the bottom
# side picked, the arc's tangent point chosen from the right-click menu,
# the dimension placed beside them; it writes `value`.
tangent_dimension() {
  local entry=$1 side=$2 value=$3 words placed
  ui_mark
  ui_step "the plate's bottom side"          plate_click 50 0
  ui_expect_new "Drawing picked line (1)" "the bottom side picked"
  ui_mark
  ui_step "right-click over the arc"         plate_click $ARC_X $ARC_Y 3
  ui_expect_new "Drawing right-click: the tool's menu" "the right click over the arc is the tool's menu"
  ui_expect_new "Drawing tool menu: Center | Tangent Near | Tangent Far | Cancel" \
    "Center, Tangent Near and Tangent Far against the bottom side"
  [ -n "$SHOT" ] && [ "$side" = far ] && ui_capture "$SHOT"
  ui_step "$entry"                           ui_logged_menu_choose "Drawing tool menu: " "$entry"
  words=$(newest "Drawing tool menu chose $side: " "the menu's choice")
  case "$words" in
    "Tangent $side point of "*) echo "ok   chose: $words" ;;
    *) ui_fail "the menu chose '$words', not the arc's $side tangent point" ;;
  esac
  ui_expect_new "Drawing picked point (2)" "the tangent point picked as the second pick"
  ui_step "the pointer beside them"          plate_hover 130 30
  placed=$(newest "Drawing preview value: " "the preview's value")
  [ "$placed" = "$value" ] || ui_fail "the preview writes '$placed', not $value"
  ui_step "where it goes, beside them"       plate_click 130 30
  ui_expect_new "Drawing annotations drawn: " "the dimension placed"
  placed=$(newest "Drawing annotations drawn: " "the annotations drawn")
  case "$placed" in
    *"= $value"*) echo "ok   placed: $placed" ;;
    *) ui_fail "the placed dimension does not write $value: $placed" ;;
  esac
  no_refusal
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "plate.mitcad" "the design opened"

ui_mark
ui_step "open Drawing1 (double-click)"     ui_double_click_logged "Browser Root/Drawings/Drawing1"
ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "the drawing opened"
ui_expect_new "Drawing sheet view " "the sheet placed"
ui_expect_new "Drawing sheet drawn: 1 views" "its top view"

echo "--- 1. Nothing picked: Near and Far cannot be chosen"
ui_mark
ui_step "Dimension"                        ui_drawing_tool "Dimension"
ui_expect_new "Drawing tool: Dimension" "the dimension tool is on"
ui_mark
ui_step "right-click over the arc"         plate_click $ARC_X $ARC_Y 3
ui_expect_new "Drawing right-click: the tool's menu" "the right click over the arc is the tool's menu"
ui_expect_new "Drawing tool menu over " "the menu names the arc"
ui_expect_new "Drawing tool menu: Center | Tangent Near (disabled) | Tangent Far (disabled) | Cancel" \
  "Tangent Near and Tangent Far wait for another pick"
ui_step "Escape (close the menu)"          ui_key Escape
ui_sync
grep -q "Drawing right-click: Esc of the tool\|Drawing tool: selection" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "the right click over the arc ended the tool"
echo "ok   the tool stays"

echo "--- 2. From the bottom side: the far and the near tangent point"
tangent_dimension "Tangent Far" far 60
tangent_dimension "Tangent Near" near 50

echo "--- 3. Elsewhere the right click is the tool's Esc"
ui_mark
ui_step "right-click on the blank sheet"   plate_click 50 120 3
ui_expect_new "Drawing right-click: Esc of the tool" "the right click elsewhere is the tool's Esc"
ui_expect_new "Drawing tool: selection" "with nothing picked, the tool ends"
ui_sync
grep -q "Drawing tool menu\|Context menu:" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "the right click that ended the tool opened a menu"
echo "ok   no menu"
no_refusal

ui_finish "UI drawing tangent menu test"
