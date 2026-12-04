#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/PickList.cpp app/view/PickList.hpp
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-drawing/src/annotate.rs tools/cli
# The pick list of a drawing's Dimension tool (mitcad#3190, GitHub
# mitcad/Mitcad#1099), through the real UI, on a design that mitcad-cli
# makes: two bars on one footprint, 200 x 20 from (0, 0), the first 20 high
# (F2.b0), the second 40 high (F4.b0), so that every edge of one lies on
# the other's in the top view, the second nearer the eye; and a block
# 20 x 20 from (300, 0) alone (F6.b0). A drawing of them with its top view
# at 1:2, the design's middle (160, 10) at (180, 160) on the sheet:
#   1. A short click on the bars' left edge picks the second bar's (the
#      click's order, as before); Esc drops it.
#   2. A press held still there lists both edges in words, the second
#      bar's first; its release picks nothing.
#   3. The pointer over the second row marks the first bar's edge; a click
#      on it picks that very edge: the dimension (its length, alone) then
#      follows the pointer.
#   4. Held on the right edge while it follows: the list again, without
#      the edge picked; Esc closes it and picks nothing.
#   5. Held there again, the second row is the second pick: placed below,
#      the dimension measures the first bar's 200 between its two edges.
#   6. A press held on the block's edge, where only it lies, opens no list:
#      its release picks it as a click.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-pick-list-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-drawing-pick-list.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
FILE=$WORK/bars.mitcad

cat > "$WORK/bars.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 200, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 200, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 40}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [300, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"expect": {"feature": "F2", "status": "ok"}},
  {"expect": {"feature": "F4", "status": "ok"}},
  {"expect": {"feature": "F6", "status": "ok"}},
  {"expect": {"bodies": 3}},
  {"cmd": "add_drawing", "size": "A3"},
  {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
    "at": [180, 160], "scale": "1:2"}
]
EOF
"$CLI" run "$WORK/bars.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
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
# design_at x y: the sheet point of the design's point (x, y) in its top view.
design_at() { awk -v x="$1" -v y="$2" 'BEGIN { printf "%.2f %.2f\n", 180 + (x - 160) / 2, 160 + (y - 10) / 2 }'; }
design_click() { ui_sync; xdotool mousemove $(sheet_at $(design_at "$1" "$2")) click 1; ui_sync; }
# design_hold x y: a left press held still there until the list opens (or,
# with "none", for a second), then released.
design_hold() {
  ui_sync
  xdotool mousemove $(sheet_at $(design_at "$1" "$2"))
  xdotool mousedown 1
  if [ "${3:-}" = none ]; then
    sleep 1
  else
    ui_expect_new "Drawing pick list at " "the held press lists what lies there"
  fi
  xdotool mouseup 1
  ui_sync
}

no_log() {
  grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$2: '$1' in the log"
  echo "ok   $2"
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

# listed: the list's rows as logged ("Edge of <name>; Edge of <name>"),
# checked to be the two bars' edges; sets TOP and LOWER to their names.
listed() {
  local rows
  rows=$(newest "Drawing pick list at " "the list's rows")
  rows=${rows#*: }
  case "$rows" in
    "2 items: Edge of "*"; Edge of "*) ;;
    *) ui_fail "not the two bars' edges listed: '$rows'" ;;
  esac
  rows=${rows#2 items: Edge of }
  TOP=${rows%%; Edge of *}
  LOWER=${rows#*; Edge of }
  [ "$TOP" != "$LOWER" ] || ui_fail "both rows name one body: '$TOP'"
  echo "ok   listed: Edge of $TOP; Edge of $LOWER"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "bars.mitcad" "the design opened"

ui_mark
ui_step "open Drawing1 (double-click)"     ui_double_click_logged "Browser Root/Drawings/Drawing1"
ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "the drawing opened"
ui_expect_new "Drawing sheet view " "the sheet placed"
ui_expect_new "Drawing sheet drawn: 1 views" "its top view"
ui_mark
ui_step "Dimension"                        ui_drawing_tool "Dimension"
ui_expect_new "Drawing tool: Dimension" "the dimension tool is on"

echo "--- 1. A short click takes the click's pick, as before"
ui_mark
ui_step "click the bars' left edge"        design_click 0 10
ui_expect_new "Drawing picked line (1): {\"body\":\"F4.b0\"" "the higher bar's edge, nearer the eye"
no_log "Drawing pick list at " "a short click opens no list"
ui_step "drop it (Esc)"                    ui_key Escape
ui_expect_new "Drawing picks dropped: Dimension" "the pick dropped"

echo "--- 2. Held still, both edges are listed; the release picks nothing"
ui_mark
ui_step "hold on the bars' left edge"      design_hold 0 10
listed
[ -n "$SHOT" ] && ui_capture "$SHOT"
no_log "Drawing picked " "the held press's release picks nothing"

echo "--- 3. The second row marked, then chosen: the lower bar's edge"
ui_mark
ui_step "point at the second row"          xdotool mousemove $(ui_logged_at "Drawing pick list row 2 Edge of $LOWER")
hovered=$(newest "Drawing pick list hover 2 Edge of $LOWER: " "the row marks its edge")
case "$hovered" in "{\"body\":\"F2.b0\""*) ;; *) ui_fail "the row marks '$hovered', not the lower bar's edge" ;; esac
echo "ok   marked: $hovered"
ui_step "click the second row"             xdotool click 1
chosen=$(newest "Drawing pick list chose 2 Edge of $LOWER: " "the row chosen")
[ "$chosen" = "$hovered" ] || ui_fail "chose '$chosen', not the marked '$hovered'"
ui_expect_new "Drawing pick list closed: chosen" "the list closed"
ui_expect_new "Drawing picked line (1): $chosen" "the chosen edge is the pick"
no_log "Drawing picked line (1): {\"body\":\"F4.b0\"" "not the higher bar's edge"

echo "--- 4. Held while the dimension follows: Esc closes the list"
ui_mark
ui_step "hold on the bars' right edge"     design_hold 200 10
listed
ui_step "close it (Esc)"                   ui_key Escape
ui_expect_new "Drawing pick list closed: Esc" "Esc closed the list"
no_log "Drawing picked line (2)" "Esc picks nothing"
no_log "Drawing picks dropped" "Esc keeps the first pick"

echo "--- 5. Held again, the second row is the second pick"
ui_mark
ui_step "hold on the bars' right edge"     design_hold 200 10
listed
ui_step "click the second row"             ui_click_logged "Drawing pick list row 2 Edge of $LOWER"
second=$(newest "Drawing pick list chose 2 Edge of $LOWER: " "the row chosen")
case "$second" in "{\"body\":\"F2.b0\""*) ;; *) ui_fail "chose '$second', not the lower bar's edge" ;; esac
ui_expect_new "Drawing picked line (2): $second" "the chosen edge is the second pick"
ui_step "where it goes, below them"        design_click 100 -30
ui_expect_new "Drawing annotations drawn: 1 = 200" "the dimension measures the lower bar between its edges"

echo "--- 6. A hold where one edge lies picks it as a click"
ui_mark
ui_step "hold on the block's left edge"    design_hold 300 10 none
ui_expect_new "Drawing picked line (1): {\"body\":\"F6.b0\"" "the release picks the block's edge"
no_log "Drawing pick list at " "one reference opens no list"
ui_step "end the tool (Esc)"               ui_key Escape
ui_step "end the tool (Esc)"               ui_key Escape

ui_finish "UI drawing pick list test"
