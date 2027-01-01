#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowBrowserHover.cpp app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/MainWindowNoticeHover.cpp app/framework/NoticePlaces.cpp
# check-all sources: app/MainWindowOrigin.cpp app/OcctViewer.cpp tools/cli
# check-all alone: each hover has a limit of 50 ms
# The browser's hover on a large assembly (mitcad#1022): a row under the
# pointer highlights its bodies in the view without meshing or computing
# anything, so that moving the pointer quickly down the rows stays smooth.
# A synthetic design made with mitcad-cli: Assembly:1 in the root holds
# Row:1 .. Row:60, each Row two occurrences of Cell, each Cell five bodies:
# 600 bodies in nested components (Root > Assembly > Row > Cell). With
# MITCAD_MESH_TRACE=1:
#   - the pointer on Assembly:1's row (its arrow opens it) highlights its
#     600 bodies, then goes down 50 rows in a row, Row:1 .. Row:50, each
#     highlighting its 10 bodies; the rows below those in sight scroll
#     into sight with the wheel as it goes;
#   - every hover's logged time ("Browser hover highlight: <row> (<n>
#     bodies), <ms> ms, <k> faces meshed") is under 50 ms, no hover meshes
#     a face, and nothing is meshed meanwhile (no "mesh-trace:
#     presentation" or "Display meshes of" line);
#   - off the rows the highlight goes; the selection stays as it was;
#   - hidden origins and construction geometry preview on hover with no
#     visibility or selection change, also during Offset Plane (mitcad#4506);
#   - a sketch's row draws the sketch (mitcad#4947): the root's Shown (light
#     bulb on) and Hidden (off), each its rectangle's 4 curves, read once,
#     drawn as one hover place; Cell's Sketch1 in Row:2's Cell:2 where that
#     occurrence places it; off the rows nothing is drawn; down the root's
#     12 sketch rows twice, the second time every sketch from the cache
#     ("cached", no model query) in under 50 ms, the selection and the
#     light bulbs unchanged;
#   - a sketch's construction curves are not drawn (mitcad#6768, GitHub
#     mitcad/Mitcad#1940): Shown, Cell's Sketch1, the 3D sketch Sweep1 and
#     Sweep2 each have a construction line besides the 4 curves their row
#     draws; Sweep2's 4 are two lines, a centre line and a projected curve.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-hover-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-browser-hover.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
export MITCAD_MESH_TRACE=1
# No pick places searched: nothing is clicked in the view here, and Offset
# Plane's input tries every face of the 600 bodies in the view, again each
# time a Floating card over the view moves (mitcad#7727), work of the tests'
# logs alone, which no user waits for.
export MITCAD_LOG_PICKS_ONLY='^$'
LIMIT_MS=50
ROWS=50

# Assembly (C1, Assembly:1) in the root, Row (C2) in it, Cell (C3) in Row
# with Sketch1's rectangle extruded five times as new bodies; Cell:2 beside
# Cell:1 in Row, then Row:2 .. Row:60 beside Row:1 in Assembly.
{
  echo '['
  echo '  {"cmd": "create_component", "name": "Assembly"},'
  echo '  {"cmd": "create_component", "name": "Row"},'
  echo '  {"cmd": "create_component", "name": "Cell"},'
  echo '  {"cmd": "sketch.create"},'
  echo '  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 16, "height": 12},'
  # A construction line, which the sketch's hover leaves out (mitcad#6768).
  echo '  {"cmd": "sketch.add_line", "sketch": "F1", "start": [3, 3], "end": [12, 8], "construction": true},'
  for i in 1 2 3 4 5; do
    echo "  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"extrude\", \"profiles\": [{\"sketch\": \"F1\", \"region\": \"$R\"}],"
    echo "    \"extent\": {\"type\": \"distance\", \"distance\": $((2 * i))}, \"operation\": \"new_body\"}},"
  done
  echo '  {"cmd": "activate_component", "component": "Row"},'
  echo '  {"cmd": "copy_occurrence", "occurrence": "Assembly:1/Row:1/Cell:1", "transform": {"translation": [20, 0, 0]}},'
  echo '  {"cmd": "activate_component", "component": "Assembly"},'
  for i in $(seq 1 59); do
    echo "  {\"cmd\": \"copy_occurrence\", \"occurrence\": \"Assembly:1/Row:1\", \"transform\": {\"translation\": [0, $((16 * i)), 0]}},"
  done
  echo '  {"cmd": "activate_component", "component": "C0"},'
  # The root's sketches (mitcad#4947), each a rectangle: Shown (F7) with
  # its light bulb on, Hidden (F8) and Sweep1 .. Sweep10 (F9 .. F18) off.
  # Construction lines that no hover draws (mitcad#6768): in Shown beside
  # its rectangle; in Sweep1 (F9), a 3D sketch, beside 4 lines; in Sweep2
  # (F10) beside two lines, a centre line and Shown's side projected.
  for f in $(seq 7 18); do
    case $f in 7) name=Shown ;; 8) name=Hidden ;; *) name=Sweep$((f - 8)) ;; esac
    case $f in
    9)
      echo '  {"cmd": "sketch3d.create"},'
      for i in 1 2 3 4; do
        echo "  {\"cmd\": \"sketch3d.add_line\", \"sketch\": \"F9\", \"start\": [-30, $((4 * i)), 0], \"end\": [-24, $((4 * i)), 3]},"
      done
      echo '  {"cmd": "sketch3d.add_line", "sketch": "F9", "start": [-22, 4, 0], "end": [-22, 16, 3], "construction": true},'
      ;;
    10)
      echo '  {"cmd": "sketch.create", "plane": "xy"},'
      echo '  {"cmd": "sketch.add_line", "sketch": "F10", "start": [-30, 20], "end": [-24, 20]},'
      echo '  {"cmd": "sketch.add_line", "sketch": "F10", "start": [-30, 24], "end": [-24, 25]},'
      echo '  {"cmd": "sketch.add_line", "sketch": "F10", "start": [-30, 28], "end": [-24, 28], "centerline": true},'
      echo '  {"cmd": "sketch.project", "sketch": "F10", "source": {"sketch": "F7", "curve": "c1"}, "linked": true},'
      echo '  {"cmd": "sketch.add_line", "sketch": "F10", "start": [-30, 32], "end": [-24, 33], "construction": true},'
      ;;
    *)
      echo '  {"cmd": "sketch.create", "plane": "xy"},'
      echo "  {\"cmd\": \"sketch.add_rectangle\", \"sketch\": \"F$f\", \"corner\": [-30, $((2 * (f - 7)))], \"width\": 8, \"height\": 6},"
      [ "$f" -ne 7 ] ||
        echo '  {"cmd": "sketch.add_line", "sketch": "F7", "start": [-28, 2], "end": [-24, 4], "construction": true},'
      ;;
    esac
    echo "  {\"cmd\": \"rename_feature\", \"uid\": \"F$f\", \"name\": \"$name\"},"
    [ "$f" -eq 7 ] || echo "  {\"cmd\": \"set_feature_visible\", \"uid\": \"F$f\", \"visible\": false},"
  done
  echo '  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 8}}},'
  echo '  {"cmd": "set_view_show", "construction": false}'
  echo ']'
} > "$WORK/assembly.json"
"$CLI" run "$WORK/assembly.json" --save "$WORK/assembly.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
UI_WINDOW_WAIT=90 ui_start_app --open "$WORK/assembly.mitcad"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_expect_log "Browser Root/Assembly:1 at" "the browser lists Assembly:1" 60
ui_sync
shown=$(grep "^Bodies shown: " "$UI_LOG" | tail -1 | sed 's/^Bodies shown: //' | tr ',' '\n' | grep -c .)
[ "$shown" -ge 500 ] || ui_fail "only $shown bodies shown, not 600"
echo "ok   $shown bodies shown"
selected_before=$(grep "^Browser selected: " "$UI_LOG" | tail -1)

# expect_hover "row" bodies: the row's hover logged since the mark (up to
# 5 s), polled without the sync key, so that the pointer goes on as soon
# as the app has taken the move.
expect_hover() {
  local i
  for i in $(seq 1 250); do
    tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Browser hover highlight: $1 ($2 bodies), " && return 0
    sleep 0.02
  done
  ui_fail "no hover highlight of $1 with $2 bodies since the mark"
}

echo "--- Down $ROWS rows in a row"
ui_mark
# A tree longer than the browser opens folded below the root (mitcad#426).
if ! ui_place_valid "Browser Root/Assembly:1/Row:1"; then
  ui_step "open Assembly:1 (its arrow)"  ui_click_logged "Browser arrow Root/Assembly:1"
  ui_expect_new "Browser Root/Assembly:1/Row:1 at" "its rows"
fi
ui_step "point at Assembly:1's row"      xdotool mousemove $(ui_logged_at "Browser Root/Assembly:1")
expect_hover "Root/Assembly:1" 600
echo "ok   Assembly:1's row highlights its 600 bodies"
for i in $(seq 1 "$ROWS"); do
  # A row below those in sight scrolls into sight first (ui_logged_at).
  xdotool mousemove $(ui_logged_at "Browser Root/Assembly:1/Row:$i")
  expect_hover "Root/Assembly:1/Row:$i" 10
done
echo "ok   Row:1 .. Row:$ROWS each highlighted their 10 bodies"
ui_step "point at the view"              xdotool mousemove $(ui_view_at 3 50)
ui_expect_new "Browser hover highlight: none (0 bodies), " "the highlight goes with the pointer"
ui_sync

hovers=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Browser hover highlight: ")
rows=$(grep -cE "^Browser hover highlight: Root/Assembly:1/Row:[0-9]+ \(10 bodies\), " <<< "$hovers")
[ "$rows" -ge "$ROWS" ] || ui_fail "$rows rows hovered, not $ROWS"
# Each line: "Browser hover highlight: <row> (<n> bodies), <ms> ms, <k> faces meshed".
slow=$(awk -F', ' -v limit="$LIMIT_MS" '{ ms = $2; sub(/ ms$/, "", ms); if (ms + 0 >= limit) print }' <<< "$hovers")
[ -z "$slow" ] || ui_fail "hovers of $LIMIT_MS ms or more: $slow"
stats=$(awk -F', ' '{ ms = $2; sub(/ ms$/, "", ms); n++; sum += ms; if (ms + 0 > max) max = ms + 0 }
  END { printf "%d hovers, mean %.2f ms, longest %.2f ms", n, sum / n, max }' <<< "$hovers")
echo "ok   every hover under $LIMIT_MS ms ($stats)"
grep -E ", [1-9][0-9]* faces meshed$" <<< "$hovers" && ui_fail "a hover meshed faces"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^mesh-trace: presentation |^Display meshes of " | head -5 |
  grep . && ui_fail "something was meshed during the hovers"
echo "ok   nothing meshed during the hovers"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "^(Selected: |View body highlights: |Visibility )" &&
  ui_fail "the hovers changed the selection or the visibility"
[ "$(grep "^Browser selected: " "$UI_LOG" | tail -1)" = "$selected_before" ] ||
  ui_fail "the selection changed with the hovers"
echo "ok   the selection and the visibility unchanged"
echo "--- Hidden origins and construction geometry"
if grep -o "Design origin .*" "$UI_LOG" | tail -1 | grep -q "light bulb on$"; then
  ui_mark
  ui_step "hide the origin" ui_click_logged "Browser eye Root/Origin"
  ui_expect_new "Visibility Root/Origin: hidden" "the origin is hidden by its eye"
fi

ui_step "open the root's Origin folder" ui_click_logged "Browser arrow Root/Origin"
ui_expect_log "Construction shown: none" "View Show hides construction geometry"

# Where a command's cards lie over the view, a card that goes (the message
# band's hint) lays the Browser out again (mitcad#5991): a hover not seen by
# then is made again from the row's place as logged then, a few times,
# before the last one waits as long as it takes.
hover_datum() {
  local at try
  for try in 1 2 3; do
    at=$(ui_logged_at "Browser $1") || ui_fail "no position for $1"
    xdotool mousemove $(ui_view_at 60 45)
    ui_sync
    ui_mark
    xdotool mousemove $at
    [ "$try" = 3 ] && break
    ui_sync
    if tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -qF -- "Browser hover datum: $1"; then
      echo "ok   preview $1"
      return
    fi
  done
  ui_expect_new "Browser hover datum: $1" "preview $1" 20
}

# The Browser card's header, clear of its rows: where the card is as logged
# (nothing when the app logs no cards).
browser_header_at() {
  local dock
  dock=$(grep -o 'browserDock [0-9]*,[0-9]*' "$UI_LOG" | tail -1)
  [ -n "$dock" ] || return 1
  awk -v d="${dock#browserDock }" -v wx="$X" -v wy="$Y" -v s="$UI_SCALE" \
    'BEGIN { split(d, p, ","); printf "%d %d\n", wx + (p[1] + 150) * s, wy + (p[2] + 16) * s }'
}

# The pointer from the row into the view. A click on a datum's row that
# starts a command's card focuses its first field and lays the cards out
# again; the jump to the view right after it may reach the Browser's rows
# without their leave (the row stays hovered in the screen at the failure,
# mitcad#5991). Then the pointer goes over the Browser's header, which takes
# it off the rows, and into the view again.
expect_datum_cleared() {
  local header
  ui_wait_idle
  ui_mark
  xdotool mousemove $(ui_view_at 60 45)
  ui_sync
  if ! tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -qF -- "Browser hover datum: none" &&
    header=$(browser_header_at); then
    echo "note: the datum preview stayed after the pointer left the rows; over the Browser's header first"
    xdotool mousemove $header
    ui_sync
    xdotool mousemove $(ui_view_at 60 45)
  fi
  ui_expect_new "Browser hover datum: none" "the datum preview clears outside the Browser"
}

for datum in XY XZ YZ X Y Z O; do
  hover_datum "Root/Origin/$datum"
done
expect_datum_cleared
ui_browser_reveal "Browser Root/Assembly:1/Row:2/Origin"
if ! ui_place_valid "Browser Root/Assembly:1/Row:2/Origin"; then
  ui_step "open Row:2" ui_click_logged "Browser arrow Root/Assembly:1/Row:2"
fi
ui_step "open the translated occurrence's Origin folder" ui_click_logged "Browser arrow Root/Assembly:1/Row:2/Origin"
hover_datum "Root/Assembly:1/Row:2/Origin/XY"
expect_datum_cleared
ui_browser_reveal "Browser Root/Construction/Plane1"
if ! ui_place_valid "Browser Root/Construction/Plane1"; then
  ui_step "open Construction" ui_click_logged "Browser arrow Root/Construction"
fi
hover_datum "Root/Construction/Plane1"
expect_datum_cleared

ui_mark
ui_step "offset plane (search)" ui_command "Offset Plane"
ui_expect_new "Command Offset Plane started" "Offset Plane started"
hover_datum "Root/Construction/Plane1"
expect_datum_cleared
hover_datum "Root/Origin/XY"
ui_pick_origin_row XY
ui_expect_new "Offset Plane Plane: 1 plane [plane xy]" "the hidden origin row still picks the plane"
expect_datum_cleared
ui_key Escape

echo "--- Sketch rows (mitcad#4947)"
ui_wait_idle
ui_sync
# expect_sketch_hover "row" read|cached|"": the row's sketch hover logged
# since the mark (up to 5 s), its rectangle's 4 curves read from the model
# or from the cache ("": either).
expect_sketch_hover() {
  local i
  for i in $(seq 1 250); do
    tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Browser hover sketch: $1 (4 curves, " |
      grep -qE ", (${2:-read|cached}), " && return 0
    sleep 0.02
  done
  ui_fail "no sketch hover of $1 (${2:-read or cached}) since the mark"
}
# hover_sketch "row" read|cached: the pointer onto the row (scrolled into
# sight first), then its hover.
hover_sketch() {
  local at
  at=$(ui_logged_at "Browser $1") || ui_fail "no position for $1"
  ui_mark
  xdotool mousemove $at
  expect_sketch_hover "$1" "$2"
}
# open_row "parent" "child": the parent's arrow clicked when its child is
# not listed yet, then the child scrolled into sight.
open_row() {
  ui_browser_reveal "Browser $2"
  ui_place_valid "Browser $2" && return 0
  ui_browser_reveal "Browser $1"
  ui_step "open $1" ui_click_logged "Browser arrow $1"
  ui_sync
  ui_browser_reveal "Browser $2"
  ui_place_valid "Browser $2" || ui_fail "$2 is not listed under $1"
}
# reveal_row "row": the row scrolled into sight by as many wheel notches as
# it takes, up first, then down. ui_browser_reveal turns back after about
# 32 rows each way, and the root's sketch rows lie below Assembly:1's rows:
# from Row:2's opened Cell:2 Shown is farther.
reveal_row() {
  local direction round
  ui_browser_reveal "Browser $1"
  for direction in up down; do
    for round in $(seq 1 40); do
      ui_place_valid "Browser $1" && return 0
      ui_browser_wheel "$direction"
    done
  done
  ui_place_valid "Browser $1" || ui_fail "$1 not scrolled into sight"
}
selected_before=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
open_row "Root/Sketches" "Root/Sketches/Shown"

xdotool mousemove $(ui_view_at 60 45)
ui_sync
hover_sketch "Root/Sketches/Shown" read
ui_expect_new "Notice hover highlighted: browser: sketch F7 (1 drawn)" "the shown sketch is drawn in the view"
hover_sketch "Root/Sketches/Hidden" read
ui_expect_new "Notice hover highlighted: browser: sketch F8 (1 drawn)" "the hidden sketch is drawn too"
ui_mark
ui_step "point at the view"              xdotool mousemove $(ui_view_at 60 45)
ui_expect_new "Browser hover sketch: none" "the sketch goes with the pointer"
ui_expect_new "Notice hover highlighted: none" "nothing is drawn after it"

# Cell's Sketch1 in Row:2's Cell:2: where that occurrence places it (Row:2
# 16 mm along Y, Cell:2 20 mm along X; the rectangle 16 x 12 at Cell's
# origin).
open_row "Root/Assembly:1" "Root/Assembly:1/Row:2"
open_row "Root/Assembly:1/Row:2" "Root/Assembly:1/Row:2/Cell:2"
open_row "Root/Assembly:1/Row:2/Cell:2" "Root/Assembly:1/Row:2/Cell:2/Sketches"
open_row "Root/Assembly:1/Row:2/Cell:2/Sketches" "Root/Assembly:1/Row:2/Cell:2/Sketches/Sketch1"
xdotool mousemove $(ui_view_at 60 45)
ui_sync
hover_sketch "Root/Assembly:1/Row:2/Cell:2/Sketches/Sketch1" read
ui_expect_new "Notice hover bounds: x 20.0 to 36.0, y 16.0 to 28.0, " "drawn where Row:2's Cell:2 places it"
xdotool mousemove $(ui_view_at 60 45)
ui_expect_new "Browser hover sketch: none" "the occurrence's sketch goes with the pointer"

# Down the root's 12 sketch rows twice: the second time every sketch comes
# from the cache (no model query) and each hover takes under 50 ms. The
# cache has no limit and each hover is timed by itself, so more rows would
# run the same lines again.
sweep=(Shown Hidden)
for k in $(seq 1 10); do sweep+=("Sweep$k"); done
for name in "${sweep[@]}"; do
  reveal_row "Root/Sketches/$name"
  at=$(ui_logged_at "Browser Root/Sketches/$name") || ui_fail "no position for $name"
  ui_mark
  xdotool mousemove $at
  # Each read once (Shown and Hidden were above, Sweep1 .. Sweep10 now).
  expect_sketch_hover "Root/Sketches/$name" ""
done
echo "ok   the first sweep read the ${#sweep[@]} sketches"
xdotool mousemove $(ui_view_at 60 45)
ui_sync
ui_mark
sweep_mark=$UI_MARK
for name in "${sweep[@]}"; do
  reveal_row "Root/Sketches/$name"
  at=$(ui_logged_at "Browser Root/Sketches/$name") || ui_fail "no position for $name"
  xdotool mousemove $at
  UI_MARK=$sweep_mark
  expect_sketch_hover "Root/Sketches/$name" cached
done
xdotool mousemove $(ui_view_at 60 45)
ui_sync
sketch_hovers=$(tail -n +$((sweep_mark + 1)) "$UI_LOG" | grep "^Browser hover sketch: Root/Sketches/")
grep -F ", read, " <<< "$sketch_hovers" && ui_fail "a repeated sketch hover queried the model"
# Each line: "Browser hover sketch: <row> (4 curves, <n> points, cached, <ms> ms)".
slow=$(sed -n 's/.*, \([0-9.]*\) ms)$/\1/p' <<< "$sketch_hovers" | awk -v limit="$LIMIT_MS" '$1 + 0 >= limit')
[ -z "$slow" ] || ui_fail "sketch hovers of $LIMIT_MS ms or more: $slow"
stats=$(sed -n 's/.*, \([0-9.]*\) ms)$/\1/p' <<< "$sketch_hovers" |
  awk '{ n++; sum += $1; if ($1 + 0 > max) max = $1 + 0 } END { printf "%d hovers, mean %.2f ms, longest %.2f ms", n, sum / n, max }')
echo "ok   every repeated sketch hover from the cache, under $LIMIT_MS ms ($stats)"
tail -n +$((sweep_mark + 1)) "$UI_LOG" | grep -qE "^(Selected: |View body highlights: |Visibility )" &&
  ui_fail "the sketch hovers changed the selection or the visibility"
[ "$(grep "^Browser selected: " "$UI_LOG" | tail -1)" = "$selected_before" ] ||
  ui_fail "the selection changed with the sketch hovers"
echo "ok   the selection and the light bulbs unchanged"

ui_crashed && ui_fail "the application crashed"

ui_finish "UI browser hover test"
