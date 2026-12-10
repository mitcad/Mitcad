#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_spacing.rs
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs tools/cli
# The Dimension tool picks where an Edge Extension's lines cross
# (mitcad#4117, GitHub mitcad/Mitcad#1400), through the real UI, on a plate
# that mitcad-cli makes: 100 x 60 x 10, its four vertical edges rounded by
# 10; a drawing of it with its top view at 1:1, the plate's middle (50, 30)
# at (200, 150) on the sheet, and an Edge Extension on the right and the top
# side's edges (their lines cross at the sharp corner (100, 60), which the
# rounding took away):
#   1. Dimension: the pointer beside the sharp corner: named in words
#      ("Drawing hover words: Intersection of Edge Extension"); a click picks
#      it as a point drawn by the edge extension.
#   2. The plate's left side as the second pick; the pointer above them:
#      the preview writes the theoretical size, 100 ("Drawing preview
#      value: 100"); the click there places a dimension that writes the
#      same, beside the Edge Extension, which is drawn as before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-extension-crossing-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-drawing-extension-crossing.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
FILE=$WORK/plate.mitcad

# The right side's and the top side's edges, picked on the sheet at the
# plate's points (100, 30) and (50, 60).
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
    "at": [200, 150], "scale": "1:1"},
  {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "edge_extension",
    "picks": [[250, 150], [200, 180]]}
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
plate_click() { ui_sync; xdotool mousemove $(sheet_at $(plate_at "$1" "$2")) click 1; ui_sync; }
plate_hover() { ui_sync; xdotool mousemove $(sheet_at $(plate_at "$1" "$2")); ui_sync; }

no_refusal() {
  grep -q "Drawing command refused" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a drawing command was refused"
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

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "plate.mitcad" "the design opened"

ui_mark
ui_step "open Drawing1 (double-click)"     ui_double_click_logged "Browser Root/Drawings/Drawing1"
ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "the drawing opened"
ui_expect_new "Drawing sheet view " "the sheet placed"
ui_expect_new "Drawing sheet drawn: 1 views" "its top view"
ui_expect_new "Drawing annotations drawn: 1 = edge_extension" "the Edge Extension drawn"

echo "--- 1. The sharp corner: named and picked"
ui_mark
ui_step "Dimension"                        ui_drawing_tool "Dimension"
ui_expect_new "Drawing tool: Dimension" "the dimension tool is on"
ui_mark
ui_step "point beside the sharp corner"    plate_hover 100.4 60.4
words=$(newest "Drawing hover words: " "the crossing in words")
[ "$words" = "Intersection of Edge Extension" ] ||
  ui_fail "the hover's words are '$words', not 'Intersection of Edge Extension'"
echo "ok   in words: $words"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "the sharp corner"                 plate_click 100.4 60.4
picked=$(newest "Drawing picked point (1): " "the crossing picked")
case "$picked" in
  *'"kind":"edge_extension"'*) echo "ok   picked: $picked" ;;
  *) ui_fail "the click picked '$picked', not where the Edge Extension's lines cross" ;;
esac

echo "--- 2. To the left side: the theoretical size"
ui_mark
ui_step "the plate's left side"            plate_click 0 30
ui_expect_new "Drawing picked line (2)" "the left side picked"
ui_expect_new "Drawing placing view" "the dimension placed next"
ui_step "the pointer above them"           plate_hover 50 85
value=$(newest "Drawing preview value: " "the preview's value")
[ "$value" = "100" ] || ui_fail "the preview writes '$value', not 100"
echo "ok   the preview writes $value"
ui_step "where it goes, above them"        plate_click 50 85
ui_expect_new "Drawing annotations drawn: 1 = edge_extension | 2 = $value" \
  "the placed dimension writes what the preview did, the Edge Extension as before"
no_refusal
ui_step "end the tool (Esc)"               ui_key Escape

ui_finish "UI drawing extension crossing test"
