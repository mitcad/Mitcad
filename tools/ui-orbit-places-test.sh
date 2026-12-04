#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: app/view/MeasurementOverlay.cpp app/view/CommentPinOverlay.cpp tools/cli
# The bodies' places the UI tests read ("Body <uid>[ in <path>] at x,y")
# are not written at each frame of a navigation (mitcad#2997, GitHub
# mitcad/Mitcad#986: an orbit of a design of many bodies wrote a line for
# every body at every frame, which kept the CPU busy while the view was
# orbited). A block in the root (F2.b0) and one in Part:1 (F4.b0 in O1):
#   - an orbit draws its frames and logs no "Body … at" line until its
#     "View navigation" line; once it ended, both blocks' places are logged,
#     where the orbit moved them;
#   - the pointer moved over the view with no button (hover frames that move
#     neither the camera nor the bodies) logs no place again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-orbit-places-test.sh [screenshot.png]

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-orbit-places.XXXXXX")
FILE=$WORK/blocks.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Part", "transform": {"translation": [50, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F3", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 15}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# Both blocks' place lines: "Body F2.b0 at x,y" and "Body F4.b0 in O1 at x,y".
PLACE_RE='^Body F[24]\.b0( in O[0-9/]+)? at -?[0-9]+,-?[0-9]+$'

# place "uid" [from line]: the block's last logged place (x,y), from the
# given log line on (1 by default).
place() {
  tail -n +"${2:-1}" "$UI_LOG" | grep -E "^Body $1( in [O0-9/]+)? at " | tail -1 |
    sed -n 's/.* at \(-\{0,1\}[0-9]*,-\{0,1\}[0-9]*\)$/\1/p'
}

# orbit: a Shift + middle drag across the view (an orbit in the default
# navigation) in twelve steps; the view logs the navigation once it ends.
orbit() {
  local i x y
  read -r x y <<< "$(ui_view_at 40 60)"
  ui_apart "$x" "$y"
  xdotool mousemove "$x" "$y" keydown shift mousedown 2
  for i in $(seq 1 12); do
    xdotool mousemove $((x + i * 12)) $((y - i * 3))
    sleep 0.05
  done
  xdotool mouseup 2 keyup shift
}

# hover: the pointer moved over the view with no button held.
hover() {
  local i x y
  read -r x y <<< "$(ui_view_at 30 30)"
  for i in $(seq 1 10); do
    xdotool mousemove $((x + i * 25)) $((y + i * 15))
    sleep 0.05
  done
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F2.b0 at " "the root's block placed"
ui_expect_log "Body F4.b0 in O1 at " "Part:1's block placed"
ui_sync
ROOT_BEFORE=$(place F2.b0)
PART_BEFORE=$(place F4.b0)
[ -n "$ROOT_BEFORE" ] || ui_fail "no place logged for the root's block"
[ -n "$PART_BEFORE" ] || ui_fail "no place logged for Part:1's block"
echo "ok   places before the orbit: F2.b0 at $ROOT_BEFORE, F4.b0 in O1 at $PART_BEFORE"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- An orbit"
ui_mark
ui_step "orbit (Shift + middle drag)"    orbit
for _ in $(seq 1 30); do
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE '^View navigation: [0-9]+ frame\(s\)' && break
  sleep 0.2
done
NAVIGATION=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -nE '^View navigation: [0-9]+ frame\(s\)' | tail -1 | cut -d: -f1)
[ -n "$NAVIGATION" ] || ui_fail "the orbit logged no 'View navigation' line"
NAVIGATION=$((UI_MARK + NAVIGATION))
LINE=$(sed -n "${NAVIGATION}p" "$UI_LOG")
FRAMES=$(sed -E 's/^View navigation: ([0-9]+) frame.*/\1/' <<< "$LINE")
[ "$FRAMES" -ge 4 ] || ui_fail "the orbit drew only $FRAMES frame(s): $LINE"
echo "ok   the orbit drew $FRAMES frames"
DURING=$(sed -n "$((UI_MARK + 1)),${NAVIGATION}p" "$UI_LOG" | grep -cE -- "$PLACE_RE")
[ "$DURING" -eq 0 ] || ui_fail "$DURING body place line(s) written during the orbit's frames"
echo "ok   no body place written during the orbit"
ui_sync
ROOT_AFTER=$(place F2.b0 $((NAVIGATION + 1)))
PART_AFTER=$(place F4.b0 $((NAVIGATION + 1)))
[ -n "$ROOT_AFTER" ] || ui_fail "the root's block's place was not logged once the orbit ended"
[ -n "$PART_AFTER" ] || ui_fail "Part:1's block's place was not logged once the orbit ended"
[ "$ROOT_AFTER" != "$ROOT_BEFORE" ] || ui_fail "the root's block's logged place did not move: $ROOT_AFTER"
[ "$PART_AFTER" != "$PART_BEFORE" ] || ui_fail "Part:1's block's logged place did not move: $PART_AFTER"
echo "ok   places once the orbit ended: F2.b0 at $ROOT_AFTER, F4.b0 in O1 at $PART_AFTER"

echo "--- Hover frames"
ui_mark
ui_step "move the pointer over the view" hover
ui_sync
HOVERED=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cE -- "$PLACE_RE")
[ "$HOVERED" -eq 0 ] || ui_fail "$HOVERED body place line(s) written while only the pointer moved"
echo "ok   no body place written while only the pointer moved"

ui_finish 'UI body places logged once a navigation ended, not at its frames'
