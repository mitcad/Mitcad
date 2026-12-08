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
# Hidden Edges off. Each picture is also read along the middle of the void's
# top run (ui-image-stats.py --line-runs, a line per check): the hidden
# run's gaps (one per 4 mm), the outline's, A-A's (two per 15.5 mm), and
# the script fails after both pictures when a run shows fewer than half the
# gaps its pen has, the outline a gap, or Hidden Edges off a line there.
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
  measure "$1"
}

STATS=$(cd "$(dirname "$0")" && pwd)/ui-image-stats.py
PROBLEMS=()
# runs what picture x0 x1 y: what the picture shows along the sheet's line
# from (x0, y) to (x1, y) (mm) into RUNS, and as a line.
runs() {
  RUNS=$(python3 "$STATS" --line-runs "$DIR/$2.png" $(sheet_at "$3" "$5") $(sheet_at "$4" "$5")) ||
    ui_fail "could not read $DIR/$2.png"
  echo "     $1 (sheet x $3 to $4, y $5): $RUNS"
  # The zoom is centred on these lines and they are at most 150 pixels to
  # either side of it: fewer pixels read means the measurement itself went
  # wrong (mitcad#3512: an awk error left every segment empty and the
  # script passed with nothing judged).
  if [ "$(field sampled)" -lt 20 ]; then
    problem "$2: $1 not measured ($(field sampled) pixels read along it)"
  fi
}
field() { printf '%s' "$RUNS" | sed -n "s/.*\"$1\": \([0-9.]*\).*/\1/p"; }
problem() {
  PROBLEMS+=("$1")
  echo "FAIL $1"
}
# dashed what period gaps x0 x1: RUNS shows at least half the gaps a pen
# of `gaps` gaps per `period` mm has along the part of x0..x1 on the screen.
dashed() {
  local mm least
  mm=$(awk -v a="$4" -v b="$5" -v s="$(field sampled)" -v l="$(field length)" \
    'BEGIN { printf "%.1f", (l > 0 ? (b - a) * s / l : 0) }')
  if awk -v m="$mm" -v p="$2" 'BEGIN { exit !(m < 2 * p) }'; then
    echo "     $1: $mm mm on the screen, too short to judge"
    return
  fi
  least=$(awk -v m="$mm" -v p="$2" -v n="$3" 'BEGIN { l = int(m / p * n / 2); print (l < 1 ? 1 : l) }')
  if [ "$(field gaps)" -ge "$least" ]; then
    echo "ok   $1: $(field gaps) gaps in $mm mm (at least $least)"
  else
    problem "$1: $(field gaps) gaps in $mm mm, at least $least expected"
  fi
}
continuous() {
  if [ "$(field sampled)" -lt 20 ]; then
    echo "     $1: off the screen, not judged"
  elif [ "$(field dashes)" = 1 ] && [ "$(field gaps)" = 0 ]; then
    echo "ok   $1: continuous"
  else
    problem "$1: $(field dashes) pieces with $(field gaps) gaps, one continuous line expected"
  fi
}
no_line() {
  if [ "$(field sampled)" -lt 20 ]; then
    echo "     $1: off the screen, not judged"
  elif [ $(($(field ink) * 50)) -le "$(field sampled)" ]; then
    echo "ok   $1: no line"
  else
    problem "$1: $(field ink) of $(field sampled) pixels inked, no line expected"
  fi
}
# measure picture: along the middle of the void's top run (at most 30 mm
# to either side of the zoom's centre, and 150 pixels): the hidden run
# (sheet y 228), the outline (y 240) and A-A (y 220).
measure() {
  local half x0 x1
  half=$(awk -v a="$(sheet_at 135 228)" -v b="$(sheet_at 155 228)" 'BEGIN {
    split(a, p, " "); split(b, q, " "); s = sqrt((q[1] - p[1]) ^ 2 + (q[2] - p[2]) ^ 2) / 20
    h = (s > 0 ? 150 / s : 30); printf "%.2f", (h > 30 ? 30 : h) }')
  x0=$(awk -v h="$half" 'BEGIN { printf "%.2f", 145 - h }')
  x1=$(awk -v h="$half" 'BEGIN { printf "%.2f", 145 + h }')
  runs "hidden run" "$1" "$x0" "$x1" 228
  case $1 in
    no-hidden*) no_line "$1: the void's top run" ;;
    *) dashed "$1: the void's top run" 4 1 "$x0" "$x1" ;;
  esac
  runs "outline" "$1" "$x0" "$x1" 240
  continuous "$1: the outline's top"
  runs "A-A" "$1" "$x0" "$x1" 220
  dashed "$1: the section line A-A" 15.5 2 "$x0" "$x1"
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
if [ ${#PROBLEMS[@]} -gt 0 ]; then
  ui_fail "the pictures show: $(printf '%s; ' "${PROBLEMS[@]}")"
fi
ui_finish "Drawing hidden runs pictures in $DIR"
