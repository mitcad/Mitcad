#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp tools/cli
# Drive Joint's ring stops at the joint's limits (mitcad#3098, GitHub
# mitcad/Mitcad#1048), through the real UI, on a design mitcad-cli makes:
# Plate:1 (a 120 x 40 x 10 block, grounded) and three discs on it, each
# turning on a revolute joint about the plate's normal:
#   - Joint1 (0 to 180 degrees, at rest 90): a typed 200 degrees is still
#     refused; the ring dragged past one limit parks at it, the Angle field
#     reading the bound and the preview without an error; dragged past the
#     other one parks there; turned on past it and back, it moves back into
#     the range at once by the turn back; kept at a limit, saved and checked
#     by mitcad-cli.
#   - Joint2 (only a maximum, 45 degrees, at rest 0): the ring stops at 45
#     one way and turns freely the other way.
#   - Joint3 (no limits): the ring turns past 180 degrees.
# Which way the ring turns on the screen does not matter: each check holds
# either way.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drive-joint-limits-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-drive-joint-limits.XXXXXX)
FILE=$WORK/limits.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
PI=3.141592653589793

# Plate (O1): F1, F2 (the body Plate); Disc1..Disc3 (O2..O4): F3/F4,
# F5/F6, F7/F8 (the bodies Disc1..Disc3); Joint1..Joint3: F9..F11.
sed "s/RECT/$RECT/g" > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Plate"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 120, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Disc1", "transform": {"translation": [20, 20, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 16},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Disc2", "transform": {"translation": [60, 20, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F5", "center": [0, 0], "diameter": 16},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Disc3", "transform": {"translation": [100, 20, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F7", "center": [0, 0], "diameter": 16},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F7", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Plate:1"},
  {"cmd": "add_joint", "kind": "revolute", "flip": true, "name": "Joint1",
    "limits": {"rz": {"min": "0 deg", "max": "180 deg", "rest": "90 deg"}},
    "a": {"occurrence": "Disc1:1", "geometry": {"body": "F4.b0", "face": "F4:start(r{c1})"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [20, 20, 10]}}},
  {"cmd": "add_joint", "kind": "revolute", "flip": true, "name": "Joint2",
    "limits": {"rz": {"max": "45 deg", "rest": "0 deg"}},
    "a": {"occurrence": "Disc2:1", "geometry": {"body": "F6.b0", "face": "F6:start(r{c1})"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [60, 20, 10]}}},
  {"cmd": "add_joint", "kind": "revolute", "flip": true, "name": "Joint3",
    "a": {"occurrence": "Disc3:1", "geometry": {"body": "F8.b0", "face": "F8:start(r{c1})"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [100, 20, 10]}}},
  {"expect": {"query": {"query": "joints"}, "result": {"joints": [
    {"name": "Joint1", "solved": true, "values": {"rz": 1.5707963267948966},
     "limits": {"rz": {"min": 0, "max": 3.141592653589793}}},
    {"name": "Joint2", "solved": true, "values": {"rz": 0}, "limits": {"rz": {"max": 0.7853981633974483}}},
    {"name": "Joint3", "solved": true}]}}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

check() {
  printf '[%s]\n' "$2" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$1"; }
  echo "ok   $1"
}

# unfold "Root/<folder>": opens a browser folder whose rows are out of sight.
unfold() {
  local last
  last=$(grep -F "Browser $1/" "$UI_LOG" | grep -v "^Browser arrow\|^Browser eye" | tail -1)
  if [[ $last == *" out of sight" ]]; then
    ui_step "open $1"                    ui_click_logged "Browser arrow $1"
  fi
}

# drive name: Drive Joint on <name> from its menu in the browser.
drive() {
  ui_mark
  ui_step "$1's menu (right click)"      ui_click_logged "Browser Root/Joints/$1" 3
  ui_step "drive $1"                     ui_menu_choose "Drive $1"
  ui_expect_new "Command Drive Joint started" "Drive Joint started on $1"
  ui_expect_new "Manipulator Drive Joint angle at" "the turn's ring"
  ui_wait_idle
  # The Command card may cover the ring (mitcad#5991): Fit puts the design
  # in the room the cards leave, and the ring's places are logged again.
  local centre
  centre=$(grep "^Ring centre Drive Joint angle at " "$UI_LOG" | tail -1 | sed 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/')
  if [ -n "$centre" ] && ui_view_covered $centre; then
    ui_mark
    ui_step "fit (F6): the ring clear of the cards" ui_key F6
    ui_expect_new "Ring centre Drive Joint angle at" "the ring's places logged again"
    ui_wait_idle
  fi
}

# ring_drag angle...: a left drag of Drive Joint's ring from its knob about
# its centre on the screen, through each screen angle given in turn (whole
# degrees from the knob, multiples of 5, moved in 5 degree steps), released
# at the last; then waits for the drag's end and its preview, and sets
# DRAGGED to the value it ended at (radians).
ring_drag() {
  local kx ky cx cy at=0 to step x y
  read -r kx ky <<< "$(ui_logged_at "Manipulator Drive Joint angle")"
  read -r cx cy <<< "$(ui_logged_at "Ring centre Drive Joint angle")"
  ui_mark
  ui_apart "$kx" "$ky"
  xdotool mousemove "$kx" "$ky" mousedown 1
  for to in "$@"; do
    step=$((to > at ? 5 : -5))
    while [ "$at" -ne "$to" ]; do
      at=$((at + step))
      read -r x y <<< "$(awk -v kx="$kx" -v ky="$ky" -v cx="$cx" -v cy="$cy" -v a="$at" 'BEGIN {
        dx = kx - cx; dy = ky - cy; r = sqrt(dx * dx + dy * dy); if (r < 50) r = 50
        t = atan2(dy, dx) + a * 3.14159265358979 / 180
        printf "%d %d\n", cx + r * cos(t) + 0.5, cy + r * sin(t) + 0.5 }')"
      xdotool mousemove "$x" "$y"
      sleep 0.03
    done
  done
  ui_sync
  xdotool mouseup 1
  ui_expect_new "Manipulator Drive Joint angle dragged to " "the drag ended"
  DRAGGED=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    sed -n "s/^Manipulator Drive Joint angle dragged to \([-0-9.e+]*\)$/\1/p" | tail -1)
  [ -n "$DRAGGED" ] || ui_fail "no value of the drag logged"
  # The sync has the release's preview started before the wait for it
  # (mitcad#7138).
  ui_sync
  ui_wait_idle
  grep -E "^Preview Drive Joint: (failed|not built)" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "the drag gave an error"
  return 0
}

# near value wanted [degrees]: whether <value> (radians) is within that many
# degrees of <wanted> (radians; default 1e-9 radians).
near() {
  awk -v v="$1" -v w="$2" -v d="${3:-}" 'BEGIN {
    tolerance = d == "" ? 1e-9 : d * 3.14159265358979 / 180
    exit !((v - w) ^ 2 <= tolerance ^ 2) }'
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_expect_log "Browser Root/Joints/Joint3" "the joints in the browser"
# A design longer than the browser opens folded below the root (mitcad#426).
unfold "Root/Joints"

echo "--- Joint1 (0 to 180 degrees): a typed angle past a limit is still refused"
drive Joint1
ui_expect_log "Drive Joint Angle: 90 deg" "the turn where it rests"
ui_mark
ui_step "200 degrees"                    ui_type_in "Panel Drive Joint input angle" "200"
ui_expect_new "Preview Drive Joint: failed" "200 degrees is past the joint's limit: refused"
ui_mark
ui_step "100 degrees"                    ui_type_in "Panel Drive Joint input angle" "100"
ui_expect_new "Preview Drive Joint: ok" "100 degrees is within the limits"
ui_wait_idle

echo "--- Joint1: the ring dragged past each limit parks at it"
ring_drag 150
if near "$DRAGGED" "$PI"; then FIRST=$PI FIRST_TEXT=180 SECOND=0 SECOND_TEXT=0
elif near "$DRAGGED" 0; then FIRST=0 FIRST_TEXT=0 SECOND=$PI SECOND_TEXT=180
else ui_fail "a drag 150 degrees on from 100 ended at $DRAGGED radians, not at a limit"
fi
echo "ok   parked at the limit, $FIRST_TEXT degrees"
ui_expect_log "Drive Joint Angle: ${FIRST_TEXT}° = " "the Angle field reads the limit"
ui_expect_new "Preview Drive Joint: ok" "previewed at the limit without an error"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ring_drag -270
near "$DRAGGED" "$SECOND" || ui_fail "a drag 270 degrees back ended at $DRAGGED radians, not at the other limit"
echo "ok   parked at the other limit, $SECOND_TEXT degrees"
ui_expect_log "Drive Joint Angle: ${SECOND_TEXT}° = " "the Angle field reads the other limit"

echo "--- Joint1: turned on past the limit and back, it moves back into the range at once"
ring_drag -40 -10
near "$DRAGGED" "$SECOND" 32 && ! near "$DRAGGED" "$SECOND" 28 ||
  ui_fail "turned 40 degrees past the limit and 30 back, it ended at $DRAGGED radians"
awk -v v="$DRAGGED" -v pi="$PI" 'BEGIN { exit !(v > 0 && v < pi) }' ||
  ui_fail "turned back, it ended outside the limits: $DRAGGED radians"
echo "ok   30 degrees back from the limit: $DRAGGED radians"
ring_drag -60
near "$DRAGGED" "$SECOND" || ui_fail "dragged past the limit again, it ended at $DRAGGED radians"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Drove joint Joint1" "kept at the limit"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "Joint1 is driven to its limit and holds there" \
  "{\"expect\": {\"query\": {\"query\": \"joints\"}, \"result\": {\"joints\": [
     {\"name\": \"Joint1\", \"solved\": true, \"position\": {\"rz\": $SECOND}, \"values\": {\"rz\": $SECOND}},
     {\"name\": \"Joint2\"}, {\"name\": \"Joint3\"}]}}}"

echo "--- Joint2 (at most 45 degrees): it stops at 45 one way and turns freely the other way"
drive Joint2
ring_drag 90
ONE=$DRAGGED
ring_drag -180
TWO=$DRAGGED
QUARTER=0.7853981633974483
if near "$ONE" "$QUARTER"; then
  near "$TWO" -2.356194490192345 2 || ui_fail "from 45 degrees 180 back, it ended at $TWO radians, not at -135 degrees"
elif near "$TWO" "$QUARTER"; then
  near "$ONE" -1.5707963267948966 2 || ui_fail "the first drag ended at $ONE radians, not at -90 degrees"
else
  ui_fail "neither drag stopped at 45 degrees: $ONE and $TWO radians"
fi
echo "ok   stopped at 45 degrees and free below: $ONE then $TWO radians"
ui_mark
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Drive Joint cancelled" "Drive Joint cancelled"

echo "--- Joint3 (no limits): the ring turns past 180 degrees"
drive Joint3
ring_drag 200
awk -v v="$DRAGGED" -v pi="$PI" 'BEGIN { a = v < 0 ? -v : v; exit !((a - 200 * pi / 180) ^ 2 <= (2 * pi / 180) ^ 2) }' ||
  ui_fail "a drag of 200 degrees ended at $DRAGGED radians"
echo "ok   turned 200 degrees: $DRAGGED radians"
ui_mark
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Drive Joint cancelled" "Drive Joint cancelled"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI drive joint limits test"
