#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewNavigation.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ParameterPicker.cpp
# check-all sources: app/view/FormCageOverlay.cpp app/view/ModeBanner.cpp app/view/VersionWatermark.cpp
# check-all sources: app/MainWindow.cpp tools/cli
# No hover pick and no places for the UI tests worked out at each frame of
# a navigation, and no more frames than are presented (mitcad#3481, GitHub
# mitcad/Mitcad#986: orbits kept the CPU busy, edge picks felt delayed).
# Fillet on a block's front top edge (its Radius arrow shown, the Edges
# input still taking edges), with MITCAD_LOG_TIMING:
#   - an orbit in many pointer moves (Shift + middle drag) picks no hover
#     ("Timing hover") and logs no place of the arrow ("Manipulator Fillet
#     ...") until its "View navigation" line; it draws no more frames than
#     Qt presented ("Timing frame" against "Timing frame swap") nor than
#     the pointer moves sent; once it ended the arrow's place is logged,
#     where the orbit moved it;
#   - wheel steps with pointer moves (no button held) between them pick no
#     hover until the zoom's navigation ends, and the hover picks once
#     where the pointer rests after it;
#   - the pointer brought onto another edge of the block then shows it as
#     the input's hover ("Command hover: edge F1.b0/...").
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-orbit-hover-test.sh [screenshot.png]

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-orbit-hover.XXXXXX") || exit 2
FILE=$WORK/block.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
EDGE='E{F1:side0|F1:top}'
ORBIT_MOVES=24

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 60, "width": 40, "height": 20, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# wait_navigation: NAVIGATION, the log line number of the first "View
# navigation" line after the mark, waited for up to 6 s.
wait_navigation() {
  local line=""
  for _ in $(seq 1 30); do
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -nE '^View navigation: [0-9]+ frame\(s\)' | head -1 | cut -d: -f1)
    [ -n "$line" ] && break
    sleep 0.2
  done
  [ -n "$line" ] || ui_fail "no 'View navigation' line after the mark"
  NAVIGATION=$((UI_MARK + line))
}

# count_between from to regex: the lines from..to of the log that match.
count_between() { sed -n "$1,$2p" "$UI_LOG" | grep -cE -- "$3"; }

# arrow_place [from line]: the Radius arrow's last logged place (x,y).
arrow_place() {
  tail -n +"${1:-1}" "$UI_LOG" | grep -E '^Manipulator Fillet sets\.0\.radius at ' | tail -1 |
    sed -n 's/.* at \(-\{0,1\}[0-9]*,-\{0,1\}[0-9]*\)$/\1/p'
}

# other_edge: the name of another edge of the block than the picked one,
# among the pick places logged last.
other_edge() {
  local start
  start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
  tail -n +"${start:-1}" "$UI_LOG" | grep -E '^Pick edge F1\.b0/' | grep -vF -- "$EDGE" | tail -1 |
    sed -n 's/^Pick edge F1\.b0\/\([^ ]*\) at .*/\1/p'
}

export MITCAD_LOG_TIMING=1
ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_sync

echo "--- Fillet on the front top edge"
ui_mark
ui_step "fillet (F)"                     ui_key f
ui_expect_new "Pick edge F1.b0/$EDGE at" "the front top edge can be picked"
ui_mark
ui_step "pick the front top edge"        ui_click_pick "edge F1.b0/$EDGE"
ui_expect_new "Fillet Edges: 1 edge" "the edge picked"
ui_expect_new "Manipulator Fillet sets.0.radius at" "Radius has an arrow"
ui_wait_idle
ui_sync
BEFORE=$(arrow_place)
[ -n "$BEFORE" ] || ui_fail "no place logged for the Radius arrow"
echo "ok   the arrow at $BEFORE before the orbit"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- An orbit in $ORBIT_MOVES pointer moves"
read -r x y <<< "$(ui_view_at 40 60)"
ui_apart "$x" "$y"
# The pointer there first: its hover is picked before the orbit starts.
xdotool mousemove "$x" "$y"
ui_sync
ui_mark
xdotool keydown shift mousedown 2
for i in $(seq 1 "$ORBIT_MOVES"); do
  xdotool mousemove $((x + i * 6)) $((y - i * 2))
  sleep 0.03
done
xdotool mouseup 2 keyup shift
wait_navigation
LINE=$(sed -n "${NAVIGATION}p" "$UI_LOG")
FRAMES=$(sed -E 's/^View navigation: ([0-9]+) frame.*/\1/' <<< "$LINE")
[ "$FRAMES" -ge 4 ] || ui_fail "the orbit drew only $FRAMES frame(s): $LINE"
echo "ok   the orbit drew $FRAMES frames"
HOVERS=$(count_between $((UI_MARK + 1)) "$NAVIGATION" '^Timing hover: ')
[ "$HOVERS" -eq 0 ] || ui_fail "$HOVERS hover pick(s) during the orbit"
echo "ok   no hover picked during the orbit"
PLACES=$(count_between $((UI_MARK + 1)) "$NAVIGATION" '^Manipulator Fillet ')
[ "$PLACES" -eq 0 ] || ui_fail "$PLACES place line(s) of the arrow written during the orbit"
echo "ok   no place of the arrow written during the orbit"
# One frame drawn per pointer move at most (the press's and the release's
# frames besides), and none that Qt did not present.
[ "$FRAMES" -le $((ORBIT_MOVES + 4)) ] || ui_fail "$FRAMES frames for $ORBIT_MOVES pointer moves"
DRAWN=$(count_between $((UI_MARK + 1)) "$NAVIGATION" '^Timing frame: ')
SWAPS=$(count_between $((UI_MARK + 1)) "$NAVIGATION" '^Timing frame swap: ')
[ "$DRAWN" -ge 1 ] || ui_fail "no 'Timing frame' line during the orbit (MITCAD_LOG_TIMING)"
[ "$DRAWN" -le $((SWAPS + 2)) ] || ui_fail "$DRAWN frames drawn during the orbit, $SWAPS presented"
echo "ok   $DRAWN frames drawn and $SWAPS presented for $ORBIT_MOVES pointer moves"
ui_sync
AFTER=$(arrow_place $((NAVIGATION + 1)))
[ -n "$AFTER" ] || ui_fail "the arrow's place was not logged once the orbit ended"
[ "$AFTER" != "$BEFORE" ] || ui_fail "the arrow's logged place did not move: $AFTER"
echo "ok   the arrow at $AFTER once the orbit ended"

echo "--- Wheel steps with pointer moves between them"
read -r x y <<< "$(ui_view_at 70 75)"
xdotool mousemove "$x" "$y"
ui_sync
ui_mark
xdotool click 5
sleep 0.1
for i in $(seq 1 8); do
  xdotool mousemove $((x + i * 4)) $((y - i * 3))
  sleep 0.04
  [ $((i % 2)) -eq 0 ] && xdotool click 5
  sleep 0.04
done
ui_expect_new "View wheel at" "the wheel reached the view"
wait_navigation
HOVERS=$(count_between $((UI_MARK + 1)) "$NAVIGATION" '^Timing hover: ')
[ "$HOVERS" -eq 0 ] || ui_fail "$HOVERS hover pick(s) during the zoom"
echo "ok   no hover picked during the zoom"
UI_MARK=$NAVIGATION
ui_sync
ui_expect_new "Timing hover: " "the hover picked where the pointer rests once the zoom ended"
ui_expect_new "Pick places:" "the pick places logged again where the zoom left them"

echo "--- The hover after the navigations"
ui_sync
OTHER=$(other_edge)
[ -n "$OTHER" ] || ui_fail "no other edge of the block among the pick places"
ui_mark
xdotool mousemove $(ui_pick_at "edge F1.b0/$OTHER")
ui_sync
ui_expect_new "Command hover: edge $OTHER of F1.b0 in " "the pointer over edge $OTHER hovers it"

ui_finish 'UI orbit and zoom: no hover pick nor places at their frames, the hover right after them'
