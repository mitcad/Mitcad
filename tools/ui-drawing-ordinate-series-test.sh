#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_spacing.rs
# check-all sources: core/model-drawing/src/annotate.rs tools/cli
# Ordinate series (mitcad#3566, GitHub mitcad/Mitcad#1206) through the real
# UI, on a design that mitcad-cli makes: a 100 x 60 plate 10 thick and a
# 20 x 20 block 20 high on it from (30, 20); a drawing of them with its top
# view at 1:1, the plate's middle (50, 30) at (200, 150) on the sheet:
#   1. Ordinate, Horizontal: the block's corner (30, 20) as the origin, then
#      three corners, each placed: the origin stays after each placement
#      ("Drawing origin kept"), the preview runs along the view's x
#      ("Drawing preview: ordinate horizontal") and writes what the placed
#      one does: 70, a negative 30, 20.
#   2. A fourth point picked, Esc while it is placed: nothing placed, the
#      origin dropped with it, the tool's own hint again.
#   3. Direction: Vertical, a new origin, the plate's corner (0, 0): two
#      values along the view's y, 40 and 60, the preview vertical
#      whichever way the pointer lies; then Direction: Horizontal with that
#      origin kept: the next value, 30, horizontal; the values placed
#      before are as they were.
#   4. Undo (Ctrl+Z) takes the last value alone back; another tool and
#      Ordinate again: the first click is an origin again.
#   5. Another sheet drops the origin (mitcad#3584): an origin and a value
#      placed from it (the origin kept), then the drawing's second sheet
#      (empty) by its tab: the tool's own hint again; the first sheet's tab
#      back: the next click on the view is an origin again, not a point
#      measured from the origin left behind.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-ordinate-series-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-drawing-ordinate-series.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
FILE=$WORK/plate.mitcad

cat > "$WORK/plate.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [30, 20], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"expect": {"feature": "F2", "status": "ok"}},
  {"expect": {"feature": "F4", "status": "ok"}},
  {"cmd": "add_drawing", "size": "A3"},
  {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
    "at": [200, 150], "scale": "1:1"},
  {"cmd": "add_drawing_sheet", "drawing": "D1"}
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
# plate_at x y: the sheet point of the design's point (x, y) in its top view.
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

# settled "logged place": waits until the place logged last for it stays
# the same over a sync and a short wait.
settled() {
  local before after
  for _ in $(seq 1 20); do
    before=$(grep -F "$1 at " "$UI_LOG" | tail -1)
    ui_sync
    sleep 0.3
    after=$(grep -F "$1 at " "$UI_LOG" | tail -1)
    [ -n "$after" ] && [ "$before" = "$after" ] && return 0
  done
  ui_fail "the place of '$1' did not settle"
}

# LABELS: the values placed so far, "1 = 70 | 2 = …", as the sheet logs
# them ("Drawing annotations drawn: …").
LABELS=""

# value_at "point x y" "place x y" along expected "description": the point
# picked (the origin is there), the pointer where the value goes: the
# preview runs along `along` and writes the expected value (a leading "-"
# stands for any minus sign); the click places a value that writes the
# same, the origin kept for the next point.
value_at() {
  local px py ax ay along expected what value id
  read -r px py <<< "$1"
  read -r ax ay <<< "$2"
  along=$3
  expected=$4
  what=$5
  ui_mark
  ui_step "$what: the point"               plate_click "$px" "$py"
  ui_expect_new "Drawing picked point (2)" "$what: the point picked as the second pick"
  ui_expect_new "Drawing placing view" "$what: its value placed next"
  ui_step "$what: the pointer where it goes" plate_hover "$ax" "$ay"
  ui_expect_new "Drawing preview: ordinate $along" "$what: the preview along the $along axis"
  value=$(newest "Drawing preview value: " "$what: the preview's value")
  case "$expected" in
  -*) [[ $value == *"${expected#-}" && $value != "${expected#-}" ]] ||
    ui_fail "$what: the preview writes '$value', not a negative ${expected#-}" ;;
  *) [ "$value" = "$expected" ] || ui_fail "$what: the preview writes '$value', not $expected" ;;
  esac
  echo "ok   $what: the preview writes $value along $along"
  ui_step "$what: where it goes"           plate_click "$ax" "$ay"
  id=$((COUNT + 1))
  LABELS=${LABELS:+$LABELS | }"$id = $value"
  ui_expect_new "Drawing annotations drawn: $LABELS" "$what: placed, writing what the preview did"
  ui_expect_new "Drawing origin kept: " "$what: the origin kept for the next point"
  ui_expect_new "Drawing hint: Click a point to dimension from the origin" "$what: the next point asked for"
  no_refusal
  COUNT=$id
}
COUNT=0

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "plate.mitcad" "the design opened"

ui_mark
ui_step "open Drawing1 (double-click)"     ui_double_click_logged "Browser Root/Drawings/Drawing1"
ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 2" "the drawing opened on its first sheet"
ui_expect_new "Drawing sheet view " "the sheet placed"
ui_expect_new "Drawing sheet drawn: 1 views" "its top view"

echo "--- 1. One origin, three values along x"
ui_mark
ui_step "Ordinate"                         ui_drawing_tool "Ordinate"
ui_expect_new "Drawing tool: Ordinate" "the ordinate tool is on"
ui_expect_new "Drawing hint: Click the origin, then the point to dimension" "the origin asked for first"
ui_mark
ui_step "the block's corner: the origin"   plate_click 30 20
ui_expect_new "Drawing picked point (1)" "the origin picked"
ui_expect_new "Drawing hint: Click a point to dimension from the origin" "the points from it asked for"
value_at "100 0" "100 -25" horizontal 70 "the plate's corner on the right"
[ -n "$SHOT" ] && ui_capture "$SHOT"
value_at "0 60" "0 85" horizontal -30 "the plate's far corner on the left"
value_at "50 40" "50 100" horizontal 20 "the block's far corner"

echo "--- 2. Esc while a value is placed: the series ends"
ui_mark
ui_step "the plate's near corner"          plate_click 0 0
ui_expect_new "Drawing picked point (2)" "a fourth point picked"
ui_expect_new "Drawing placing view" "its value placed next"
ui_step "Esc"                              ui_key Escape
ui_expect_new "Drawing picks dropped: Ordinate" "the point and the origin dropped"
ui_expect_new "Drawing hint: Click the origin, then the point to dimension" "an origin asked for again"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Drawing origin kept: "; then
  ui_fail "Esc placed the value"
fi

echo "--- 3. Direction: Vertical, a second series from another origin"
ui_mark
settled "Drawing panel drawingOption_along"
ui_step "Direction: Vertical"              ui_click_logged "Drawing panel drawingOption_along"
ui_key Home Down Return
ui_expect_new "Drawing option along: vertical" "vertical next"
ui_mark
ui_step "the plate's near corner: origin"  plate_click 0 0
ui_expect_new "Drawing picked point (1)" "the new origin picked"
# Each placed beside the view, one of them also above it: the axis stays
# the view's y wherever the pointer is.
value_at "50 40" "-30 40" vertical 40 "the block's far corner"
value_at "100 60" "130 80" vertical 60 "the plate's far corner"
ui_mark
settled "Drawing panel drawingOption_along"
ui_step "Direction: Horizontal"            ui_click_logged "Drawing panel drawingOption_along"
ui_key Home Return
ui_expect_new "Drawing option along: horizontal" "horizontal again, the origin kept"
value_at "30 20" "30 -40" horizontal 30 "the block's near corner"
echo "ok   the values placed before kept: $LABELS"

echo "--- 4. Undo takes the last value back alone; another tool drops the origin"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
LABELS=${LABELS% | 6 = *}
ui_expect_new "Drawing annotations drawn: $LABELS" "the five values before it kept"
ui_mark
ui_step "Dimension"                        ui_drawing_tool "Dimension"
ui_expect_new "Drawing tool: Dimension" "another tool"
ui_step "Ordinate again"                   ui_drawing_tool "Ordinate"
ui_expect_new "Drawing tool: Ordinate" "the ordinate tool again"
ui_expect_new "Drawing hint: Click the origin, then the point to dimension" "an origin asked for"
ui_mark
ui_step "the plate's corner on the right"  plate_click 100 0
ui_expect_new "Drawing picked point (1)" "the click is an origin again"
ui_step "end the series (Esc)"             ui_key Escape
ui_expect_new "Drawing picks dropped: Ordinate" "the origin dropped"
ui_step "end the tool (Esc)"               ui_key Escape

echo "--- 5. Another sheet drops the origin (mitcad#3584)"
ui_mark
ui_step "Ordinate"                         ui_drawing_tool "Ordinate"
ui_expect_new "Drawing tool: Ordinate" "the ordinate tool is on"
ui_expect_new "Drawing hint: Click the origin, then the point to dimension" "the origin asked for first"
ui_mark
ui_step "the block's corner: the origin"   plate_click 30 20
ui_expect_new "Drawing picked point (1)" "the origin picked"
ui_expect_new "Drawing hint: Click a point to dimension from the origin" "the points from it asked for"
ui_mark
ui_step "the plate's corner on the right"  plate_click 100 0
ui_expect_new "Drawing picked point (2)" "a point picked as the second pick"
ui_expect_new "Drawing placing view" "its value placed next"
ui_step "where its value goes"             plate_click 100 -25
ui_expect_new "Drawing origin kept: " "placed, the origin kept for the next point"
ui_expect_new "Drawing hint: Click a point to dimension from the origin" "the next point asked for"
no_refusal
# The second sheet by its tab: the origin was on the first (dropPicks,
# mitcad#759); the tool stays, asking for an origin.
ui_mark
settled "Drawing Sheet tab 2"
ui_step "the second sheet's tab"           ui_click_logged "Drawing Sheet tab 2"
ui_expect_new "Drawing sheet 2 shown" "the second sheet shown"
ui_expect_new "Drawing sheet drawn: 0 views" "its empty sheet"
ui_expect_new "Drawing hint: Click the origin, then the point to dimension" "the origin dropped: an origin asked for"
ui_mark
settled "Drawing Sheet tab 1"
ui_step "the first sheet's tab"            ui_click_logged "Drawing Sheet tab 1"
ui_expect_new "Drawing sheet 1 shown" "the first sheet shown again"
ui_expect_new "Drawing sheet drawn: 1 views" "its top view"
# Back on the first sheet the origin is not there any more: a click on a
# corner is a new origin, nothing placed from the one left behind.
ui_mark
ui_step "the block's far corner"           plate_click 50 40
ui_expect_new "Drawing picked point (1)" "the click is an origin again"
ui_expect_new "Drawing hint: Click a point to dimension from the origin" "the points from the new origin asked for"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q -e "Drawing picked point (2)" -e "Drawing placing view"; then
  ui_fail "the origin left on the first sheet was kept across the sheet switch"
fi
no_refusal
ui_step "end the series (Esc)"             ui_key Escape
ui_expect_new "Drawing picks dropped: Ordinate" "the new origin dropped"
ui_step "end the tool (Esc)"               ui_key Escape

ui_finish "UI drawing ordinate series test"
