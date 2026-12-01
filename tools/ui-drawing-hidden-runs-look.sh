#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The hidden runs of a hollow rounded part on the screen (mitcad#2780,
# follow-up of mitcad#2772, GitHub mitcad/Mitcad#849): a one-off visual
# check, not a recurring test (its name is not ui-*-test.sh, so no check
# picks it up; cli.drawing_hollow_hidden_runs checks the same drawing's
# lines, SVG and PDF). The part mitcad-cli makes from
# tools/cli/tests/drawing_hollow_hidden_runs.json (a 130 x 110 x 40 block,
# its front right top corner rounded R18, hollowed 12 mm inside), its front
# view on A3 at 1:1 with Hidden Edges and Tangent Edges and the section
# A-A (the block's (x, z) at (85 + x, 200 + z) on the sheet), opened in the
# drawing workspace with the sheet fitted and zoomed in about the void's
# top run (12 notches of the wheel), the screen saved each time; then the
# same with the front view's Hidden Edges off:
#   <dir>/hidden-fit.png      <dir>/hidden-zoom.png
#   <dir>/no-hidden-fit.png   <dir>/no-hidden-zoom.png
# and the app's logs as <dir>/hidden.log and <dir>/no-hidden.log.
# Each hidden run of the void should show one dashed line with its gaps at
# both zooms, the outline continuous, A-A a chain line; no dashed line with
# Hidden Edges off.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-hidden-runs-look.sh <dir>

source "$(dirname "$0")/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-drawing-hidden-runs-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
SCRIPT=$(cd "$(dirname "$0")" && pwd)/cli/tests/drawing_hollow_hidden_runs.json
trap 'ui_cleanup' EXIT
FILE=$DIR/hollow.mitcad
OFF_FILE=$DIR/hollow-no-hidden.mitcad

"$CLI" run "$SCRIPT" --save "$FILE" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail "mitcad-cli made no part"; }
cat > "$DIR/no-hidden.json" << EOF
[{"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "style": {"hidden_lines": false, "tangent_edges": true}}]
EOF
"$CLI" run "$DIR/no-hidden.json" --open "$FILE" --save "$OFF_FILE" >> "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail "mitcad-cli did not turn Hidden Edges off"; }

# sheet_at x y: the screen position of a sheet point (mm), from the logged
# "Drawing sheet view x0,y0 x1,y1 x2,y2" (sheet points (0, 0), (100, 0),
# (0, 100)); as tools/ui-drawing-mark-width-look.sh.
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
# The void's top run, 28 mm up the block, half way along it: the block's
# point (60, 28).
RUN="145 228"

shot() {
  ui_sync
  sleep 1
  ui_capture "$DIR/$1.png"
  echo "ok   $DIR/$1.png"
}

# pictures prefix design: the design opened, its drawing opened (the sheet
# fitted) and pictured, zoomed in about the void's top run and pictured.
pictures() {
  ui_start_app --open "$2" --no-native-dialogs
  ui_expect_log "$(basename "$2")" "the design opened"
  ui_mark
  ui_step "open Drawing1 (double-click)"   ui_double_click_logged "Browser Root/Drawings/Drawing1"
  ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "the drawing opened"
  ui_expect_new "Drawing sheet drawn: 2 views" "its front view and the section A-A"
  shot "$1-fit"
  ui_mark
  ui_step "zoom in (12 notches)"           xdotool mousemove $(sheet_at $RUN) click --repeat 12 --delay 30 4
  ui_expect_new "Drawing sheet view " "the sheet zoomed in"
  shot "$1-zoom"
  cp -f "$UI_LOG" "$DIR/$1.log"
  ui_stop_app
}

ui_start_display
echo "--- Hidden Edges on"
pictures hidden "$FILE"
echo "--- Hidden Edges off"
pictures no-hidden "$OFF_FILE"
ui_finish "Drawing hidden runs pictures in $DIR"
