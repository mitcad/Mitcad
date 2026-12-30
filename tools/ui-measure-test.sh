#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands app/framework core/model-api/src tools/cli
# check-all sources: app/MainWindowMeasureHistory.cpp
# check-all sources: app/MainWindowMeasurements.cpp app/MainWindowSelection.cpp app/PickContext.cpp app/PickContext.hpp
# check-all sources: app/view/MeasurementWire.cpp app/view/MeasurementWire.hpp
# check-all sources: app/view/MeasureReadoutOverlay.cpp app/view/MeasureReadoutOverlay.hpp
# check-all sources: app/view/ViewCube.cpp app/view/ViewCube.hpp app/OcctViewerCubePlace.cpp
# Measure through the real UI, in the Floating layout (four of the five
# pictures, below, in the Docked one), on two cylinders of radius 5, 20
# high (Body1 about Z through the origin, Body2 through (30, 40)) and a
# block 10 x 10 x 20 at (20, -30) (Body3). Axes (mitcad#647):
#   - A round face: its axis through its centre in the panel, drawn as a
#     line ("axis lines 1").
#   - Two round faces: parallel, the surfaces 40 apart, the axes 50; in
#     the view the distance's callouts, the Axis distance's and both
#     picks' (mitcad#5213; one pick: its own callout only).
#   - A round face against the block's top: square to it, no axis
#     distance.
#   - Two top rims: the axes' and the centres' distance.
# The panel's layout (mitcad#1010), at the default width: top to bottom
# the picks, the result, the history, Close; no control's text clipped,
# every result row on one line, the numbers of the pair and both groups on
# one decimal axis with one units' column (mitcad#4540); the pair's values first (the distance, then Δx, Δy
# and Δz as rows under it, mitcad#1167), then a group per pick titled by
# its kind; a value copied from its context menu; Close and Esc close it.
# The history (mitcad#648): folded, unfolded from its header; the three
# measurements as three rows, newest first, in the next panel; the first
# shown again (its picks back, its lines drawn, no new row); one row copied
# from its context menu, all rows and Clear from the ⋯ menu. Show Δx Δy
# Δz in the View, Also show in inches and the history's header as far
# apart with the history unfolded as folded, a panel's spare height not
# spread between them (mitcad#5666; in the pictures too). After the design
# is opened again: no rows, then one measurement's row shown again in the
# next panel.
# The picks' preference (mitcad#869), on a block extruded to both sides of its
# shown sketch, from the top: the two corners where the sketch's points lie
# give the body's vertices; with Sketch Curves and Points the two sketch
# points. Each distance's line has two end marks; a sketch corner against the
# line that ends there is a zero distance with one end mark and no line
# (mitcad#2989). Two vertices' and two sketch points' distance is named
# Distance, a point and a line's Minimum distance (mitcad#3611).
#
# At the Floating card's default width, two top discs: their Total boundary
# length, the longest name, wrapped inside the name column or on one line,
# never with its value under it or cut, both on the one decimal axis
# (mitcad#4646).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# The callouts in the view keep clear of the view's own controls
# (mitcad#5504): with both round faces picked, Selection 2's callout by
# Body2's top no longer lies under the orientation cube's Pan and Zoom
# buttons. No callout lies over another's anchor or across its leader
# (mitcad#5663): the Minimum distance's callout no longer hides the Axis
# distance's anchor and leader. In the Floating layout the Measure card on
# the upper right starts below the cube's axis triad: its X, Y and Z ends
# and letters are clear of every card (mitcad#5669, "Orientation cube axes
# clear of the cards"), in the Floating picture too.
# With both round faces picked, Selection 2 takes the picks with the
# accent fill and says Selecting… (mitcad#5732), checked in the run without
# pictures too (mitcad#5767), and in the picture run in the Docked layout,
# light and dark, and in the Floating one.
#
# With a picture's path, the pictures are taken at the end in a window high
# enough for Measure's whole page unscrolled (mitcad#5504): both picks'
# groups and the history under them in sight, every callout clear of the
# view's controls. All are in the Docked layout but <name>-floating.png
# (mitcad#7721). The two round faces (the picture's path), the history
# unfolded with the first measurement shown again and the pointer on the
# second row (<name>-history.png: the selected and the hovered row's bands
# in the light theme, mitcad#5767), the two discs in the Floating layout at
# the card's default width (<name>-floating.png), the two round
# faces in the dark theme (<name>-dark.png) and there the history
# unfolded, its first row shown again and the pointer on the second, so
# that the selected and the hovered row's bands show in the dark theme
# (<name>-dark-history.png, mitcad#5724; mitcad#5668's bands). With
# MITCAD_MEASURE_PICTURES_ONLY=1 too, the pictures' part alone
# (tools/ui-measure-pictures-test.sh).
# Usage: tools/ui-measure-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
# The pictures' tall window needs a higher screen than the default 1000
# (mitcad#5504); the steps before them keep the 1280 x 800 window.
if [ -n "$SHOT" ]; then
  UI_SCREEN_HEIGHT=1500
fi
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-measure.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

cat > "$WORK/axes.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [30, 40], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [20, -30], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/axes.json" --save "$WORK/axes.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# logged_y "text": the y of the last "<text> at x,y".
logged_y() { grep -F "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at [0-9]*,\([0-9]*\).*/\1/p'; }

# refit_beside_card: with Measure open, the view fitted (F6) into the room
# its card leaves over the view (mitcad#5991), and the pick places it logs
# again waited for (a view that the fit did not change may log none).
refit_beside_card() {
  local lines
  lines=$(wc -l < "$UI_LOG")
  ui_step "fit (F6) beside Measure's card" ui_key F6
  for _ in $(seq 1 25); do
    grep -q "^Pick places:" < <(tail -n +$((lines + 1)) "$UI_LOG") && break
    sleep 0.2
  done
  ui_sync
}

# row_gaps: ROW_GAPS set to the distances from Show Δx Δy Δz in the View
# to Also show in inches and from it to the History's header,
# "<first> <second>" (mitcad#5666).
row_gaps() {
  ui_sync
  local components other history
  components=$(logged_y "Measure show components")
  other=$(logged_y "Measure show other unit")
  history=$(logged_y "Measure history")
  [ -n "$components" ] && [ -n "$other" ] && [ -n "$history" ] ||
    ui_fail "a row under the result is not logged: Show Δx Δy Δz $components, Also show $other, History $history"
  [ "$components" -lt "$other" ] && [ "$other" -lt "$history" ] ||
    ui_fail "the rows under the result are out of order: Show Δx Δy Δz $components, Also show $other, History $history"
  ROW_GAPS="$((other - components)) $((history - other))"
}

# expect_row_gaps "<gaps folded>" what: the rows under the result as far
# apart as with the History folded (mitcad#5666): the panel's spare height
# goes below its content, not between these rows, when the History unfolds.
expect_row_gaps() {
  row_gaps
  [ "$ROW_GAPS" = "$1" ] ||
    ui_fail "the rows under the result spread apart $2: Show Δx Δy Δz, Also show and History $ROW_GAPS apart, folded $1"
  echo "ok   the rows under the result as far apart $2 as folded ($ROW_GAPS)"
}

# expect_callouts_clear: every callout of the readout in the view clear of
# the view's own controls (mitcad#5504): the orientation cube's corner with
# its Home, Pan and Zoom buttons, the watermark, the cards.
expect_callouts_clear() {
  ui_sync
  local line
  line=$(grep -F "Measure readout callouts " "$UI_LOG" | tail -1)
  [ "$line" = "Measure readout callouts clear of the view's controls" ] ||
    ui_fail "a callout lies over the view's controls: ${line:-not logged}"
  echo "ok   every callout clear of the view's controls (the cube's Pan and Zoom buttons among them)"
  # mitcad#5663: no callout over another's anchor or across its leader
  # (the Minimum distance's over the Axis distance's anchor and leader).
  line=$(grep -F "Measure readout anchors " "$UI_LOG" | tail -1)
  [ "$line" = "Measure readout anchors and leaders in sight" ] ||
    ui_fail "a callout covers another's anchor or leader: ${line:-not logged}"
  echo "ok   every callout's anchor and leader in sight"
}

# expect_axes_clear: the orientation cube's axis triad with its X, Y and Z
# letters clear of every card over the view (mitcad#5669: the Measure card
# on the upper right covered the X axis's end and letter).
expect_axes_clear() {
  ui_sync
  local line
  line=$(grep -F "Orientation cube axes " "$UI_LOG" | tail -1)
  [ "$line" = "Orientation cube axes clear of the cards" ] ||
    ui_fail "a card covers the orientation cube's axis triad: ${line:-not logged}"
  echo "ok   the orientation cube's axis triad and its letters clear of the cards"
}

# expect_callouts_off_bodies [picks]: no callout over a shown body
# (mitcad#5664, the pictures): there is free room beside the three small
# bodies, so neither a pick's callout over the rim it names nor a
# component's over the block. With "picks", only the picks' callouts.
expect_callouts_off_bodies() {
  ui_sync
  local line
  line=$(grep -F "Measure readout over the bodies: " "$UI_LOG" | tail -1)
  [ -n "$line" ] || ui_fail "the callouts' places over the bodies are not logged"
  if [ "${1:-}" = picks ]; then
    [[ $line == *pick1\ \(* || $line == *pick2\ \(* ]] && ui_fail "a pick's callout lies over a body: $line"
    echo "ok   the picks' callouts off the bodies ($line)"
    return
  fi
  [ "$line" = "Measure readout over the bodies: none" ] || ui_fail "a callout lies over a body: $line"
  echo "ok   every callout off the bodies"
}

# expect_all_in_sight [rows]: Measure's page whole in the panel, unscrolled
# (mitcad#5504, the pictures): both picks' groups with every row and the
# history's header above Close; with "rows", the history's rows in sight
# too.
expect_all_in_sight() {
  ui_sync
  local since=$((UI_MARK + 1)) view close y line key
  local -a keys
  view=$(tail -n +"$since" "$UI_LOG" | grep "^Panel Measure view y " | tail -1)
  if [ -n "$view" ]; then
    [[ $view == *", scrolled 0 of 0"* ]] || ui_fail "the panel's page scrolls: $view"
  fi
  # Its places since the mark: this panel's, not an earlier one's.
  new_y() { tail -n +"$since" "$UI_LOG" | grep -F "$1 at " | tail -1 | sed -n 's/.* at [0-9]*,\([0-9]*\).*/\1/p'; }
  close=$(new_y "Panel Measure Close")
  [ -n "$close" ] || ui_fail "Close is not logged"
  for key in "Panel Measure result group 1" "Panel Measure result group 2" "Measure history"; do
    y=$(new_y "$key")
    [ -n "$y" ] && [ "$y" -lt "$close" ] || ui_fail "$key is not in sight above Close: y '$y', Close $close"
  done
  mapfile -t keys < <(tail -n +"$since" "$UI_LOG" |
    sed -n 's/^Panel Measure result \([12] .*\) \(at [0-9]*,[0-9]*\|out of sight\)$/\1/p' | sort -u)
  [ "${#keys[@]}" -gt 0 ] || ui_fail "no pick's row is logged"
  for key in "${keys[@]}"; do
    line=$(tail -n +"$since" "$UI_LOG" | grep -F "Panel Measure result $key " |
      grep -E " (at [0-9]+,[0-9]+|out of sight)$" | tail -1)
    [[ $line == *" out of sight" ]] && ui_fail "the row $key is out of sight"
    y=${line##*,}
    [ "$y" -lt "$close" ] || ui_fail "the row $key is below the page's view: y $y, Close $close"
  done
  echo "ok   both picks' groups whole (${#keys[@]} rows) and the history above Close, nothing scrolled"
  if [ "${1:-}" = rows ]; then
    mapfile -t keys < <(tail -n +"$since" "$UI_LOG" |
      sed -n 's/^\(Measure history row [0-9]*\) \(at [0-9]*,[0-9]*\|out of sight\)$/\1/p' | sort -u)
    [ "${#keys[@]}" -gt 0 ] || ui_fail "no history row is logged"
    for key in "${keys[@]}"; do
      line=$(tail -n +"$since" "$UI_LOG" | grep -F "$key " | grep -E " (at [0-9]+,[0-9]+|out of sight)$" | tail -1)
      [[ $line == *" out of sight" ]] && ui_fail "$key is out of sight"
      y=${line##*,}
      [ "$y" -lt "$close" ] || ui_fail "$key is below the page's view: y $y, Close $close"
    done
    echo "ok   the history's ${#keys[@]} rows in sight"
  fi
}

# tall_window: the pictures' window (mitcad#5504), high enough for Measure's
# whole page unscrolled, which the 800 px window scrolls away: the Docked
# panel's with the history unfolded, and the Floating card's, which has
# only the room between the orientation cube and the message band
# (mitcad#7613).
tall_window() {
  ui_step "a tall window"                  xdotool windowsize "$UI_WINDOW" 1280 1460
  ui_sync
  eval "$(xdotool getwindowgeometry --shell "$UI_WINDOW")"
}

# body2_left_of_card: in the Floating layout the command card (x from about
# 990) covers Body2 after the fit: zoomed out about Body1, a wheel notch at
# a time, until Body2 lies left of the card (as the Windows test does,
# mitcad#648).
body2_left_of_card() {
  local b1x b1y b2x b2y
  read -r b1x b1y <<< "$(ui_logged_at 'Body F2.b0')"
  for _ in $(seq 1 12); do
    read -r b2x _ <<< "$(ui_logged_at 'Body F4.b0')"
    [ $((b2x - X)) -lt $((960 * UI_SCALE)) ] && break
    ui_mark
    xdotool mousemove "$b1x" "$b1y" click 5
    # The notch's glide ended (mitcad#3367), then the places logged anew.
    ui_expect_new "View wheel zoom " "zoomed out a notch"
    ui_sync
  done
  read -r b2x b2y <<< "$(ui_logged_at 'Body F4.b0')"
  [ $((b2x - X)) -lt $((960 * UI_SCALE)) ] || ui_fail "Body2 stays under the command card at $b2x,$b2y"
  echo "ok   Body2 left of the command card"
}

# expect_layout: the panel in the order of the task (mitcad#1010), top to
# bottom the picks, the result, the history and Close (no actions row:
# keeping is the Make tab's, mitcad#1049); at most the default 300 wide;
# no control's text clipped; every result row on one line.
expect_layout() {
  ui_sync
  local pick result history close width
  pick=$(logged_y "Panel Measure input b")
  result=$(logged_y "Panel Measure result Minimum distance")
  history=$(logged_y "Measure history")
  close=$(logged_y "Panel Measure Close")
  [ -n "$pick" ] && [ -n "$result" ] && [ -n "$history" ] && [ -n "$close" ] ||
    ui_fail "a place is not logged: picks $pick, result $result, history $history, Close $close"
  [ "$pick" -lt "$result" ] && [ "$result" -lt "$history" ] ||
    ui_fail "not in the task's order: picks $pick, result $result, history $history"
  # Close at the bottom, under the page that scrolls (mitcad#655): below
  # the panel's view when it is logged, else below the history.
  local bottom=$history view
  view=$(grep "^Panel Measure view y " "$UI_LOG" | tail -1 | sed -n 's/^Panel Measure view y -\{0,1\}[0-9]* to \(-\{0,1\}[0-9]*\),.*/\1/p')
  [ -n "$view" ] && bottom=$view
  [ "$close" -gt "$bottom" ] || ui_fail "Close is not at the bottom: Close $close, the panel's view or the history ending at $bottom"
  echo "ok   top to bottom: picks $pick, result $result, history $history, Close $close (under $bottom)"
  width=$(grep -o "Panel Measure width [0-9]* of" "$UI_LOG" | tail -1 | sed 's/[^0-9]//g')
  [ -n "$width" ] && [ "$width" -le 300 ] || ui_fail "the panel is '$width' wide, not within the default 300"
  grep -F "Measure controls" "$UI_LOG" | tail -1 | grep -qF "Measure controls: none clipped" ||
    ui_fail "a control's text is clipped at $width: $(grep -F "Measure controls" "$UI_LOG" | tail -1)"
  grep -F "Panel Measure inputs" "$UI_LOG" | tail -1 | grep -qF "Panel Measure inputs: none clipped" ||
    ui_fail "a pick's label or the filter's text is clipped at $width: $(grep -F "Panel Measure inputs" "$UI_LOG" | tail -1)"
  echo "ok   no control's text clipped at $width, the picks' labels and the filter's text whole"
  grep -F "Panel Measure result: " "$UI_LOG" | tail -1 | grep -q "rows, one line each$" ||
    ui_fail "a result row does not fit its line: $(grep -F "Panel Measure result: " "$UI_LOG" | tail -1)"
  echo "ok   $(grep -F "Panel Measure result: " "$UI_LOG" | tail -1 | sed 's/.*: //') at $width"
  # One decimal axis and one units' column for the pair's values and both
  # groups (mitcad#4540): a single x each, the distance, Δy and both picks'
  # Diameter and Area on it.
  local axis
  axis=$(grep -F "Panel Measure result decimal axis x " "$UI_LOG" | tail -1)
  [[ $axis =~ ^Panel\ Measure\ result\ decimal\ axis\ x\ [0-9]+,\ units\ x\ [0-9]+:\ Minimum\ distance,\ .*Δy.*1\ Diameter.*1\ Area.*2\ Diameter.*2\ Area ]] ||
    ui_fail "the result's numbers are not on one decimal axis: $axis"
  echo "ok   the pair's values and both groups on one decimal axis (${axis#Panel Measure result decimal axis })"
}

# The wheel's zoom glides whatever the desktop asks for: body2_left_of_card
# waits for the glide's end.
export MITCAD_REDUCED_MOTION=0
ui_start_display
# Everything up to the pictures; not indented, for its here-documents.
if [ -z "$SHOT" ] || [ "${MITCAD_MEASURE_PICTURES_ONLY:-}" != 1 ]; then
ui_start_app --open "$WORK/axes.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- A round face's axis"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "measure started"
# Measure's card lies over the view's right side (mitcad#5991): the bodies
# fitted again into the room it leaves, as a user would, so that the
# picks' callouts find room beside them there.
refit_beside_card
ui_mark
ui_step "pick Body1's round face"          ui_click_pick "face F2.b0/F2:side(c1)"
ui_expect_new "Inspect Measure: area 628.319, radius 5, diameter 10, axis (0, 0, 10) along (0, 0, " \
  "its axis through its centre"
ui_expect_new "axis lines 1" "the axis drawn through it"
ui_expect_new "Measure readout: 0 lines (), 1 callouts (pick1: Diameter = 10 mm, Area = 628.319 mm²), no marks" \
  "one pick: its own callout only (mitcad#5213)"

echo "--- Parallel axes"
ui_mark
ui_step "pick Body2's round face"          ui_click_pick "face F4.b0/F4:side(c1)"
ui_expect_new "axis (30, 40, 10) along (0, 0, " "the second axis"
ui_expect_new "distance 40, angle 0 deg, axis distance 50, axis lines 2" \
  "the surfaces 40 apart, the axes parallel and 50 apart, both drawn"
# The view's readout (mitcad#5213): the Minimum distance stays the main
# callout with its components, the Axis distance has one of its own, and
# both picks keep theirs.
ui_expect_new "Measure readout: 2 lines (Δx, Δy), 6 callouts (distance: Minimum distance = 40 mm | dx: Δx = 24 mm | dy: Δy = 32 mm | axis: Axis distance = 50 mm | pick1: Diameter = 10 mm, Area = 628.319 mm² | pick2: Diameter = 10 mm, Area = 628.319 mm²), marks 1 and 2" \
  "the distance's, the Axis distance's and both picks' callouts"
ui_expect_new "Measure readout callout axis at " "the Axis distance's callout placed"
ui_expect_new "Measure readout callout pick1 at " "Selection 1's callout kept after the second pick"
ui_expect_new "Measure readout callout pick2 at " "Selection 2's callout"
# Selection 2's callout by Body2's top, under the cube's corner: clear of
# the cube's Pan and Zoom buttons, which covered its rows (mitcad#5504).
expect_callouts_clear
# Each pick's callout beside its body, not over the rim it names
# (mitcad#5664).
expect_callouts_off_bodies picks

echo "--- The panel's layout (mitcad#1010)"
ui_expect_new "Panel Measure result values: Minimum distance = 40 mm, Δx = 24 mm, Δy = 32 mm, Δz = 0 mm, Angle = 0°, Axis distance = 50 mm" \
  "the pair's values first, the distance first, Δx, Δy and Δz under it"
ui_expect_new "Panel Measure result Selection 1: cylindrical face: Diameter = 10 mm, Radius = 5 mm, Area = 628.319 mm²" \
  "then the first pick's group, titled by its kind"
ui_expect_new ", Axis through = (0, 0, 10), Axis direction = (0, 0, " "its axis as two rows"
ui_expect_new "Panel Measure result Selection 2: cylindrical face: Diameter = 10 mm" "and the second pick's"
ui_expect_new "Panel Measure result 2 Axis direction at" "its rows laid out"
# Selection 2, taking the picks, in the accent and in words, in the run
# without pictures too (mitcad#5767: the picture runs' checks of
# mitcad#5732 were the only ones, and a check without a picture's path
# never ran them).
ui_expect_new "Panel Measure selecting b shows the accent fill: Selecting…" \
  "Selection 2 takes the picks: the accent fill, Selecting…"
ui_expect_new "Measure history at" "the history under the result"
grep -F "Measure history at " "$UI_LOG" | tail -1 | grep -q "(folded)$" || ui_fail "the history is not folded"
echo "ok   the history folded"
expect_layout
# Δx, Δy and Δz as rows of their own right under the distance, in sight
# without hovering (mitcad#1167): from (3, 4) on Body1's face to (27, 36)
# on Body2's.
distance=$(logged_y "Panel Measure result Minimum distance")
dx=$(logged_y "Panel Measure result Δx")
dy=$(logged_y "Panel Measure result Δy")
dz=$(logged_y "Panel Measure result Δz")
angle=$(logged_y "Panel Measure result Angle")
[ -n "$dx" ] && [ -n "$dy" ] && [ -n "$dz" ] && [ -n "$angle" ] ||
  ui_fail "Δx, Δy, Δz or Angle is not laid out: Δx $dx, Δy $dy, Δz $dz, Angle $angle"
[ "$distance" -lt "$dx" ] && [ "$dx" -lt "$dy" ] && [ "$dy" -lt "$dz" ] && [ "$dz" -lt "$angle" ] ||
  ui_fail "not under the distance: Minimum distance $distance, Δx $dx, Δy $dy, Δz $dz, Angle $angle"
echo "ok   Δx, Δy and Δz shown as rows under the distance, above the angle"
ui_mark
ui_step "right-click the distance"         ui_click_logged "Panel Measure result Minimum distance" 3
ui_expect_new "Context menu: Copy" "its context menu"
ui_step "Copy"                             ui_menu_choose "Copy"
ui_expect_new "Panel Measure result copied Minimum distance: 40 mm" "its number and unit copied"
ui_mark
ui_step "Close"                            ui_click_logged "Panel Measure Close"
ui_expect_new "Panel Measure Close clicked" "Close clicked"
ui_expect_new "Closed Measure" "measure closed"

echo "--- A round face against a plane"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_step "pick Body1's round face"          ui_click_pick "face F2.b0/F2:side(c1)"
ui_expect_new "axis lines 1" "its axis"
ui_step "pick the block's top"             ui_click_pick "face F6.b0/F6:end($R)"
ui_expect_new "angle 90 deg, axis lines 1" "square to the top, no axis distance"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"

echo "--- Two rims"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_step "pick Body1's top rim"             ui_click_pick "edge F2.b0/E{F2:end(r{c1})|"
ui_expect_new "Inspect Measure: length 31.416, radius 5, diameter 10, axis (0, 0, 20) along" "the rim's axis"
ui_step "pick Body2's top rim"             ui_click_pick "edge F4.b0/E{F4:end(r{c1})|"
ui_expect_new "axis distance 50, center distance 50, axis lines 2" "the axes and the centres 50 apart"
ui_expect_new "Panel Measure result Selection 1: circular edge: Diameter = 10 mm" "a rim's group"
ui_step "close (Esc)"                      ui_key Escape
ui_expect_new "Command Measure cancelled" "Esc closes it"

echo "--- The history (mitcad#648)"
# The three measurements above, each a row (a pick's own row became the
# pair's when the second came), newest first, kept across the panels.
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Measure history: 3 rows" "three rows"
ui_expect_new "Measure history row 3: Edge of Body1" "the rims' row first"
ui_expect_new "Edge of Body2: Radius 5 mm, Diameter 10 mm, Radius 5 mm, Diameter 10 mm, Minimum distance 40 mm, Angle 0" \
  "with their values"
ui_expect_new ", Axis distance 50 mm, Center distance 50 mm" "and their axes' and centres' distances"
ui_expect_new "Measure history row 2: Face of Body1" "the round face against the top"
ui_expect_new "Face of Body3: Radius 5 mm, Diameter 10 mm, Minimum distance" "with its distance"
ui_expect_new ", Angle 90" "and its angle"
ui_expect_new "Measure history row 1: Face of Body1" "the parallel faces last"
ui_expect_new "Face of Body2: Radius 5 mm, Diameter 10 mm, Radius 5 mm, Diameter 10 mm, Minimum distance 40 mm, Angle 0" \
  "with their values"
grep "Measure history row 1: " "$UI_LOG" | tail -1 | grep -q ", Axis distance 50 mm" ||
  ui_fail "row 1 has no axis distance"
ui_expect_new "Measure history row 1 out of sight" "the history folded as the panel opens"
ui_expect_new "Measure history at" "its header laid out"
# No result yet: a panel with spare height (Docked) had it go between
# the rows under the result when the History unfolded (mitcad#5666).
row_gaps
FOLDED_GAPS=$ROW_GAPS
ui_mark
ui_step "unfold the history"               ui_click_logged "Measure history"
ui_expect_new "Measure history opened" "unfolded"
ui_expect_new "Measure history row 1 at" "its rows laid out"
expect_row_gaps "$FOLDED_GAPS" "with the History unfolded"
# The rows' menus while the panel has no result yet, as the Windows test
# does in its low window.
ui_mark
ui_step "right-click the first row"        ui_click_logged "Measure history row 1" 3
ui_expect_new "Measure history row 1 menu" "its context menu"
ui_expect_new "Context menu: Show | Copy" "Show and Copy"
ui_step "Copy"                             ui_menu_choose "Copy"
ui_expect_new "Measure history copied row 1: 1 | Face of Body1" "the row copied as tab-separated text"
ui_mark
ui_step "the history's ⋯ menu"             ui_click_logged "Measure history menu"
ui_expect_new "Context menu: Copy All | Clear" "Copy All and Clear"
ui_step "Copy All"                         ui_menu_choose "Copy All"
ui_expect_new "Measure history copied 3 rows: 3 | Edge of Body1" "every row, newest first"
ui_expect_new " / 1 | Face of Body1" "down to the first"
ui_mark
ui_step "show the first again"             ui_click_logged "Measure history row 1"
ui_expect_new "Measure history showed row 1" "shown again"
ui_expect_new "Measure Selection 2: 1 face" "its picks back in the inputs"
ui_expect_new "distance 40, angle 0 deg, axis distance 50, axis lines 2" "measured again, its lines drawn"
grep -q "Measure history: 4 rows" "$UI_LOG" && ui_fail "showing a row again added one"
expect_layout
# The picks' groups folded: the history comes up again.
ui_mark
ui_step "fold the first pick's group"      ui_click_logged "Panel Measure result group 1"
ui_expect_new "Panel Measure result group 1 folded" "folded"
ui_expect_new "Panel Measure result 1 Diameter out of sight" "its rows hidden"
ui_sync
ui_step "fold the second pick's group"     ui_click_logged "Panel Measure result group 2"
ui_expect_new "Panel Measure result group 2 folded" "folded"
ui_sync
expect_row_gaps "$FOLDED_GAPS" "with the picks' groups folded and the History unfolded"
ui_mark
ui_step "the history's ⋯ menu"             ui_click_logged "Measure history menu"
ui_expect_new "Context menu: Copy All | Clear" "its menu again"
ui_step "Clear"                            ui_menu_choose "Clear"
ui_expect_new "Measure history Clear clicked" "Clear chosen"
ui_expect_new "Measure history cleared" "cleared"
ui_expect_new "Measure history: 0 rows" "no rows"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"

echo "--- The history in the Floating layout"
ui_stop_app
ui_start_app --open "$WORK/axes.mitcad" --chrome=floating
ui_step "fit (F6)"                         ui_key F6
body2_left_of_card
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Measure history: 0 rows" "a design opened: no rows"
ui_step "pick Body1's round face"          ui_click_pick "face F2.b0/F2:side(c1)"
ui_step "pick Body2's round face"          ui_click_pick "face F4.b0/F4:side(c1)"
ui_expect_new "axis distance 50, axis lines 2" "measured"
ui_expect_new "Panel Measure result Minimum distance at" "the result laid out"
ui_expect_new "Panel Measure selecting b shows the accent fill: Selecting…" \
  "Selection 2 takes the picks: the accent fill, Selecting… (Floating, mitcad#5767)"
expect_layout
expect_axes_clear
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Measure history: 1 rows" "one row"
ui_expect_new "Measure history row 1: Face of Body1" "the parallel faces"
ui_expect_new "Measure history at" "its header laid out"
ui_step "unfold the history"               ui_click_logged "Measure history"
ui_expect_new "Measure history opened" "unfolded"
ui_expect_new "Measure history row 1 at" "its row laid out"
ui_step "show it again"                    ui_click_logged "Measure history row 1"
ui_expect_new "Measure history showed row 1" "shown again"
ui_expect_new "distance 40, angle 0 deg, axis distance 50, axis lines 2" "measured again"
expect_layout
ui_mark
ui_step "Close"                            ui_click_logged "Panel Measure Close"
ui_expect_new "Closed Measure" "measure closed"

echo "--- A long name at the Floating card's default width (mitcad#4646)"
# Body1's and Body2's top discs: each pick's group has its Total boundary
# length, the card's longest name. At the Floating card's default width the
# name wraps at its spaces inside the one name column where the values do
# not fit beside it on one line, its value beside its first line on the
# card's decimal axis: no row's value under its name, nothing cut.
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "measure started"
ui_step "pick Body1's top"                 ui_click_pick "face F2.b0/F2:end(r{c1})"
ui_expect_new "Measure Selection 1: 1 face" "the first top"
ui_step "pick Body2's top"                 ui_click_pick "face F4.b0/F4:end(r{c1})"
ui_expect_new "Measure Selection 2: 1 face" "the second top"
ui_expect_new "Panel Measure result Selection 2: planar face: " "the second pick's group, a planar face"
ui_expect_new "Total boundary length = 31.416 mm" "with its Total boundary length"
ui_expect_new "Panel Measure result 2 Total boundary length at" "its row laid out"
ui_sync
since=$((UI_MARK + 1))
width=$(tail -n +"$since" "$UI_LOG" | grep -o "Panel Measure width [0-9]* of" | tail -1 | sed 's/[^0-9]//g')
result=$(tail -n +"$since" "$UI_LOG" | grep -F "Panel Measure result: " | tail -1)
[[ $result == *"rows, one line each" ]] ||
  ui_fail "at the Floating card's width ${width:-?} a row is under its name or cut: $result"
echo "ok   ${result#Panel Measure result: } at the Floating card's width ${width:-?}"
axis=$(tail -n +"$since" "$UI_LOG" | grep -F "Panel Measure result decimal axis x " | tail -1)
[[ $axis =~ ^Panel\ Measure\ result\ decimal\ axis\ x\ [0-9]+,\ units\ x\ [0-9]+:\ .*1\ Area,\ 1\ Total\ boundary\ length.*2\ Area,\ 2\ Total\ boundary\ length ]] ||
  ui_fail "the Total boundary lengths are not on the card's one decimal axis: $axis"
echo "ok   both Total boundary lengths on the one decimal axis (${axis#Panel Measure result decimal axis })"
wrapped=$(tail -n +"$since" "$UI_LOG" | grep -F "Panel Measure result names wrapped in the name column: " | tail -1)
if [ -n "$wrapped" ]; then
  IFS=',' read -r -a keys <<< "${wrapped#Panel Measure result names wrapped in the name column: }"
  for key in "${keys[@]}"; do
    [[ $key =~ ^\ ?[12]\ Total\ boundary\ length$ ]] ||
      ui_fail "a shorter name than Total boundary length wraps: $wrapped"
  done
  echo "ok   wrapped in the name column, the values beside them: ${wrapped#Panel Measure result names wrapped in the name column: }"
else
  echo "ok   every name on one line beside its value at ${width:-?}"
fi
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"

echo "--- A shown sketch in the body's middle plane (mitcad#869)"
# A block 120 x 70 extruded 15 to each side of its sketch, which is shown:
# seen from the top, the sketch's corner points lie on the block's top
# corners and its lines on the top edges. Faces, Edges and Vertices takes
# the body's vertex there; Sketch Curves and Points the sketch's points.
cat > "$WORK/middle.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-60, -35], "width": 120, "height": 70},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "symmetric", "distance": 15, "full_length": false}, "operation": "new_body"}},
  {"cmd": "set_feature_visible", "uid": "F1", "visible": true}
]
EOF
"$CLI" run "$WORK/middle.json" --save "$WORK/middle.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
ui_stop_app
ui_start_app --open "$WORK/middle.mitcad"
ui_step "top view (search)"                ui_command "Top View"
ui_step "fit (F6)"                         ui_key F6
# Measure's card lies over the block's right corners after that fit
# (mitcad#5991): the block fitted again into the room the card leaves, and
# Measure started afresh, so that the sketch's points are logged where the
# view shows them now.
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "measure started"
refit_beside_card
ui_step "close (Esc)"                      ui_key Escape
ui_expect_new "Command Measure cancelled" "measure closed"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "measure started"
ui_expect_new "Sketch entity F1/p5 at" "the sketch is shown, its corner points pickable"
ui_expect_new "Pick vertex F2.b0/" "the block's top corners have pick places over the sketch's points"
ui_sync
# The two top corners at the ends of the sketch's first line (c1, from
# (-60, -35) to (60, -35)), where its points p5 and p6 lie in the view.
start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
mapfile -t corners < <(tail -n +"${start:-1}" "$UI_LOG" | grep -F "Pick vertex F2.b0/" |
  grep -F "side(c1[c4,c2])" | sed -n 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/p')
[ "${#corners[@]}" -eq 2 ] || ui_fail "the first line's two top corners: ${#corners[@]} pick places"
read -r c1x c1y <<< "${corners[0]}"
read -r c2x c2y <<< "${corners[1]}"
read -r s5x s5y <<< "$(ui_logged_at "Sketch entity F1/p5")"
read -r s6x s6y <<< "$(ui_logged_at "Sketch entity F1/p6")"
# Each corner within a sketch point's pick width (8 pixels) of p5 or p6.
for corner in "$c1x $c1y" "$c2x $c2y"; do
  read -r cx cy <<< "$corner"
  cx=$((X + cx * UI_SCALE))
  cy=$((Y + cy * UI_SCALE))
  near=0
  for point in "$s5x $s5y" "$s6x $s6y"; do
    read -r px py <<< "$point"
    [ $(((cx - px) * (cx - px) + (cy - py) * (cy - py))) -le $((64 * UI_SCALE * UI_SCALE)) ] && near=1
  done
  [ "$near" = 1 ] || ui_fail "the corner at $cx,$cy is not under a sketch point"
done
echo "ok   the corners lie under the sketch's points"
ui_mark
ui_step "pick a top corner"                xdotool mousemove $((X + c1x * UI_SCALE)) $((Y + c1y * UI_SCALE)) click 1
ui_expect_new "Measure Selection 1: 1 vertex" "the body's vertex, not the sketch point on it"
ui_step "pick the other top corner"        xdotool mousemove $((X + c2x * UI_SCALE)) $((Y + c2y * UI_SCALE)) click 1
ui_expect_new "Measure Selection 2: 1 vertex" "the other body vertex"
ui_expect_new "distance 120" "the corners 120 apart"
ui_expect_new "Panel Measure result values: Distance = 120 mm, " "two vertices' distance named Distance (mitcad#3611)"
# Its dimension line with an end mark at each corner (mitcad#2989).
ui_expect_new "Preview measurement wire lines: from " "the line between the corners drawn"
ui_expect_new "; end marks 2" "with its two end marks"
ui_sync
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Measure Selection [12]: 1 sketch point" && ui_fail "a sketch point was picked"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "measure started"
ui_step "Selection Filter: Sketch Curves and Points" ui_choose "Panel Measure input filter" 2
ui_expect_new "Measure: Selection Filter = Sketch Curves and Points" "sketch geometry asked for"
ui_step "pick the sketch's corner p5"      ui_click_logged "Sketch entity F1/p5"
ui_expect_new "Measure Selection 1: 1 sketch point" "the sketch point"
ui_step "pick its corner p6"               ui_click_logged "Sketch entity F1/p6"
ui_expect_new "Measure Selection 2: 1 sketch point" "the other sketch point"
ui_expect_new "distance 120" "the points 120 apart"
ui_expect_new "Panel Measure result values: Distance = 120 mm, " "two sketch points' distance named Distance (mitcad#3611)"
ui_expect_new "Panel Measure result Selection 1: sketch point: X = " "the sketch points' groups, X, Y and Z (mitcad#3551)"
# The readout in the view (mitcad#3551): the components' lines from point 1
# to point 2 and their callouts, the same values as the panel's rows.
ui_expect_new "Measure readout: " "the readout over the view"
ui_expect_new "marks 1 and 2" "the distance's points marked 1 and 2"
ui_expect_new "; end marks 2" "the points' line with its two end marks"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"

echo "--- Coincident points: a zero distance and one mark (mitcad#2989)"
# The sketch's corner p5 against the line c1 that ends there: the closest
# points coincide, so the view draws one end mark and no line, and Measure
# stays open for new picks.
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "measure started"
ui_step "Selection Filter: Sketch Curves and Points" ui_choose "Panel Measure input filter" 2
ui_expect_new "Sketch entity F1/c1 at" "the sketch's curves pickable"
ui_step "pick the sketch's corner p5"      ui_click_logged "Sketch entity F1/p5"
ui_expect_new "Measure Selection 1: 1 sketch point" "the sketch point"
ui_step "pick the line c1 through it"      ui_click_logged "Sketch entity F1/c1"
ui_expect_new "Measure Selection 2: 1 sketch curve" "the line it ends"
ui_expect_new "Preview measurement wire lines: none; end marks 1" "a zero distance: one end mark, no line"
ui_expect_new "Panel Measure result values: Minimum distance = 0 mm" "the zero distance in the panel"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"

fi # not the pictures alone

if [ -n "$SHOT" ]; then
  echo "--- The pictures in a tall window (mitcad#5504)"
  # Each in a window high enough for Measure's whole page unscrolled: both
  # picks' groups with every row and the history under them in sight, and
  # every callout in the view clear of the view's controls.
  ui_stop_app
  # Docked, for this picture and its history's, as the dark ones below: the
  # steps before the pictures run in the Floating layout only, and
  # <name>-floating.png shows that one (mitcad#7721). A start that names no
  # layout is Floating (mitcad#7356).
  # The toolbar's icons only, as in a Docked run's own starts.
  ui_icons_only
  ui_start_app --open "$WORK/axes.mitcad" --chrome=docked
  tall_window
  ui_step "fit (F6)"                       ui_key F6
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Command Measure started" "measure started"
  ui_step "pick Body1's round face"        ui_click_pick "face F2.b0/F2:side(c1)"
  ui_step "pick Body2's round face"        ui_click_pick "face F4.b0/F4:side(c1)"
  ui_expect_new "axis distance 50, axis lines 2" "the two round faces measured"
  ui_expect_new "Panel Measure result 2 Axis direction at" "the second pick's group laid out"
  # Selection 2, taking the picks, in the accent and in words (mitcad#5732:
  # the Docked one was the plain gray button).
  ui_expect_new "Panel Measure selecting b shows the accent fill: Selecting…" \
    "Selection 2 takes the picks: the accent fill, Selecting… (Docked)"
  expect_layout
  expect_callouts_clear
  expect_callouts_off_bodies
  expect_all_in_sight
  # The rows under the result in the folded History's picture (mitcad#5666).
  row_gaps
  SHOT_GAPS=$ROW_GAPS
  ui_capture "$SHOT"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"
  # A second measurement for the history: the two top rims.
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Command Measure started" "measure started"
  ui_step "pick Body1's top rim"           ui_click_pick "edge F2.b0/E{F2:end(r{c1})|"
  ui_step "pick Body2's top rim"           ui_click_pick "edge F4.b0/E{F4:end(r{c1})|"
  ui_expect_new "axis distance 50, center distance 50, axis lines 2" "the rims measured"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"
  # The history unfolded, the first measurement shown again: both its
  # picks' groups and the two rows under them.
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Measure history: 2 rows" "two rows"
  ui_expect_new "Measure history at" "its header laid out"
  ui_step "unfold the history"             ui_click_logged "Measure history"
  ui_expect_new "Measure history opened" "unfolded"
  ui_expect_new "Measure history row 1 at" "its rows laid out"
  ui_mark
  ui_step "show the first again"           ui_click_logged "Measure history row 1"
  ui_expect_new "Measure history showed row 1" "shown again"
  ui_expect_new "distance 40, angle 0 deg, axis distance 50, axis lines 2" "measured again"
  ui_expect_new "Panel Measure result 2 Axis direction at" "the second pick's group laid out"
  expect_layout
  expect_callouts_clear
  expect_callouts_off_bodies
  expect_all_in_sight rows
  # As far apart as in the folded History's picture (mitcad#5666).
  expect_row_gaps "$SHOT_GAPS" "in the unfolded History's picture"
  # The pointer on the second row (hovered) beside the first (selected), so
  # that both bands show in the light theme too (mitcad#5767; the pointer
  # stayed on the row it showed again, so only the selected band showed).
  ROW2_AT=$(ui_logged_at "Measure history row 2") || ui_failed_within "$ROW2_AT"
  # shellcheck disable=SC2086 # x and y as two words
  ui_step "the pointer on the second row"  xdotool mousemove $ROW2_AT
  ui_sync
  ui_capture "${SHOT%.png}-history.png"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"

  # The two top discs in the Floating layout at the card's default width
  # (mitcad#4646), after the two round faces, which leave a history row.
  ui_stop_app
  ui_start_app --open "$WORK/axes.mitcad" --chrome=floating
  tall_window
  ui_step "fit (F6)"                       ui_key F6
  body2_left_of_card
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_step "pick Body1's round face"        ui_click_pick "face F2.b0/F2:side(c1)"
  ui_step "pick Body2's round face"        ui_click_pick "face F4.b0/F4:side(c1)"
  ui_expect_new "axis distance 50, axis lines 2" "the two round faces measured"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Measure history: 1 rows" "one row"
  ui_step "pick Body1's top"               ui_click_pick "face F2.b0/F2:end(r{c1})"
  ui_expect_new "Measure Selection 1: 1 face" "the first top"
  ui_step "pick Body2's top"               ui_click_pick "face F4.b0/F4:end(r{c1})"
  ui_expect_new "Measure Selection 2: 1 face" "the second top"
  ui_expect_new "Panel Measure result 2 Total boundary length at" "the second pick's group laid out"
  ui_expect_new "Panel Measure selecting b shows the accent fill: Selecting…" \
    "Selection 2 takes the picks: the accent fill, Selecting… (Floating, mitcad#5732)"
  expect_callouts_clear
  expect_callouts_off_bodies
  expect_all_in_sight
  expect_axes_clear
  ui_capture "${SHOT%.png}-floating.png"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"

  # The two round faces in the dark theme (mitcad#4540), in the Docked
  # layout as the light picture shows them; a start with the Theme
  # preference Dark, its settings written afresh (as
  # tools/ui-message-band-test.sh does).
  ui_stop_app
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[appearance]\ntheme=dark\n\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_icons_only
  ui_start_app --open "$WORK/axes.mitcad" --chrome=docked
  ui_expect_log "Theme: dark (preference" "the dark theme is taken"
  tall_window
  ui_step "fit (F6)"                       ui_key F6
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_step "pick Body1's round face"        ui_click_pick "face F2.b0/F2:side(c1)"
  ui_step "pick Body2's round face"        ui_click_pick "face F4.b0/F4:side(c1)"
  ui_expect_new "axis distance 50, axis lines 2" "measured in the dark theme"
  ui_expect_new "Panel Measure result 2 Axis direction at" "the second pick's group laid out"
  ui_expect_new "Panel Measure selecting b shows the accent fill: Selecting…" \
    "Selection 2 takes the picks: the accent fill, Selecting… (Docked, dark, mitcad#5732)"
  expect_layout
  expect_callouts_clear
  expect_callouts_off_bodies
  expect_all_in_sight
  ui_capture "${SHOT%.png}-dark.png"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"
  # The history's bands in the dark theme (mitcad#5724, mitcad#5668): a
  # second measurement, the history unfolded, its first row shown again
  # (selected) and the pointer on the second row (hovered).
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_step "pick Body1's top rim"           ui_click_pick "edge F2.b0/E{F2:end(r{c1})|"
  ui_step "pick Body2's top rim"           ui_click_pick "edge F4.b0/E{F4:end(r{c1})|"
  ui_expect_new "axis distance 50, center distance 50, axis lines 2" "the rims measured in the dark theme"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Measure history: 2 rows" "two rows in the dark theme"
  ui_expect_new "Measure history at" "its header laid out"
  ui_step "unfold the history"             ui_click_logged "Measure history"
  ui_expect_new "Measure history opened" "unfolded"
  ui_expect_new "Measure history row 1 at" "its rows laid out"
  ui_mark
  ui_step "show the first again"           ui_click_logged "Measure history row 1"
  ui_expect_new "Measure history showed row 1" "shown again"
  ui_expect_new "Panel Measure result 2 Axis direction at" "the second pick's group laid out"
  expect_all_in_sight rows
  ROW2_AT=$(ui_logged_at "Measure history row 2") || ui_failed_within "$ROW2_AT"
  # shellcheck disable=SC2086 # x and y as two words
  ui_step "the pointer on the second row"  xdotool mousemove $ROW2_AT
  ui_sync
  ui_capture "${SHOT%.png}-dark-history.png"
  echo "ok   the pictures: $SHOT, ${SHOT%.png}-history.png, ${SHOT%.png}-floating.png, ${SHOT%.png}-dark.png, ${SHOT%.png}-dark-history.png"
  ui_step "close (Enter)"                  ui_key Return
  ui_expect_new "Closed Measure" "measure closed"
fi

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI measure test"
