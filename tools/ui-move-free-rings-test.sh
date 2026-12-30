#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/MoveDragMotion.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionProxy.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/Command.hpp
# check-all sources: tools/ui-move-rings-lib.sh
# Free Move's rings turn about the axis they are drawn on, also after a
# turn (mitcad#4553), through the real UI with held drags of the red (X)
# ring after the Z Angle was set to -96 deg, in Move/Copy, Pose Component
# and Move Face (one set of inputs and handles). On a design mitcad-cli
# makes: Body1 (F2.b0), a 40 x 20 x 10 block in the root, Component1:1
# (O1), a 30 x 20 x 10 block 100 mm along X, and the root's other body (F6.b0, named after
# the component's body), a 40 x 20 x 10 block 100 mm along -X.
#   - The X ring's drag sets the Y and the Z Angle as well ("Panel
#     <command>: the drag of rx to ... sets ry ..., rz ..."): the turn
#     about the ring's axis after the Z turn, read back into the three
#     angles. Before, the X Angle alone changed, which turned the part
#     about the move's X turned by the Z Angle (nearly about Y).
#   - Move/Copy's Y ring after a Z Angle of -90 deg, there and back and all
#     the way round (mitcad#6118; ui-move-rings-lib.sh): the X Angle alone
#     changes, the Y Angle stays 0, and turned back to its start the ring
#     gives the angles they had. Before, the three angles swapped to the
#     other set that makes the same turn near 135 deg, and the last step
#     back was never taken.
#   - Move/Copy and Pose Component draw the bodies during the drag where
#     the exact preview of the last angles then draws them (within
#     0.000001 mm), or the exact preview showed them at the release; OK
#     moves Body1, Pose Component's Cancel leaves Component1:1 as it was.
#   - Move Face's drag sets the same angles (its exact previews only).
# Where the turn goes in the design (about the ring's axis through the
# moved middle, a turned parent, Y Angles near 90 deg) is checked by
# app/tests/drag_proxy.cpp (testFreeRingDrag).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-free-rings-test.sh
source "$(dirname "$0")/ui-test-lib.sh"
source "$(dirname "$0")/ui-move-rings-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-move-free-rings.XXXXXX") || exit 2
# UI_KEEP_WORK=1 keeps the design and the application's log.
trap 'ui_cleanup; [ -n "${UI_KEEP_WORK:-}" ] || rm -rf "$WORK"' EXIT
FILE=$WORK/design.mitcad
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
TOP2="F6:end($R)"
export MITCAD_LOG_TIMING=1

# new_line "regex": the first line since the mark that matches.
new_line() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -m1 -E -- "$1"; }
# last_line "regex": the last line since the mark that matches.
last_line() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E -- "$1" | tail -1; }

# held_drag "logged text" dx dy: a held left drag from the last "<text> at
# x,y" by (dx, dy) pixels in 120 moves 16 ms apart, then the release.
held_drag() {
  local fx fy i steps=120 args=()
  read -r fx fy <<< "$(ui_logged_at "$1")"
  ui_apart "$fx" "$fy"
  args=(mousemove "$fx" "$fy" mousedown 1)
  for ((i = 1; i <= steps; i++)); do
    args+=(mousemove $((fx + $2 * i / steps)) $((fy + $3 * i / steps)) sleep 0.016)
  done
  xdotool "${args[@]}" mouseup 1
}

# ring_drag command key degrees: a held drag of a ring's knob that turns
# it by about that many degrees on the screen about its logged centre, as
# tools/ui-move-drag-test.sh does.
ring_drag() {
  local kx ky cx cy d
  read -r kx ky <<< "$(ui_logged_at "Manipulator $1 $2")"
  read -r cx cy <<< "$(ui_logged_at "Ring centre $1 $2")"
  d=$(awk -v kx="$kx" -v ky="$ky" -v cx="$cx" -v cy="$cy" -v deg="$3" 'BEGIN {
    a = deg * atan2(1, 1) / 45; x = kx - cx; y = ky - cy
    if (x * x + y * y < 400) exit 1
    printf "%d %d\n", x * cos(a) - y * sin(a) - x, x * sin(a) + y * cos(a) - y }') ||
    ui_fail "the $2 ring's knob ($kx $ky) lies within 20 px of its centre ($cx $cy)"
  held_drag "Manipulator $1 $2" $d
}

# x_ring_after_z_turn command: the Z Angle set to -96 deg, then the X ring
# dragged; its drag sets the Y and the Z Angle too.
x_ring_after_z_turn() {
  local line
  ui_mark
  ui_step "Z Angle -96"                  ui_type_in "Panel $1 input rz" "-96"
  ui_wait_idle
  ui_expect_log "Manipulator $1 rx at " "$1: the X ring" > /dev/null
  ui_focus_main
  ui_mark
  ring_drag "$1" rx 60
  ui_expect_new "Manipulator $1 rx dragged to " "$1: the X ring released" 20
  line=$(last_line "^Panel $1: the drag of rx to ")
  [ -n "$line" ] ||
    ui_fail "$1: the X ring's drag changed the X Angle alone: it turned about X turned by the Z Angle, not about the ring"
  [[ $line == *" sets "*"ry "* ]] || ui_fail "$1: the X ring's drag left the Y Angle as it was: $line"
  [[ $line == *" sets "*"rz "* ]] || ui_fail "$1: the X ring's drag left the Z Angle at -96 deg: $line"
  echo "ok   $1: the X ring's drag turns about the ring (${line#*: the drag of })"
}

# exact_agrees command: the exact preview of the last angles replaced the
# provisional motion where the motion drew the first moved body, or showed
# them already when the button went up.
exact_agrees() {
  local last line apart
  last=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed "\#^Manipulator $1 rx dragged to #q" |
    grep -E "^Drag proxy $1: (shown for |hidden: )" | tail -1)
  if [[ $last == "Drag proxy $1: hidden: the exact preview shows "* ]]; then
    echo "ok   $1: the exact preview showed the last angles when the button went up"
    return
  fi
  ui_expect_new "Drag proxy $1: the exact preview of " "$1: the exact preview of the last angles replaces the proxy" 30
  line=$(new_line "Drag proxy $1: the exact preview of .* replaced it ")
  if [[ $line =~ ,\ ([0-9.]+)\ mm\ from\ the\ proxy$ ]]; then
    apart=${BASH_REMATCH[1]}
    awk -v d="$apart" 'BEGIN { exit !(d <= 0.000001) }' ||
      ui_fail "$1: the exact preview draws the body $apart mm from where the drag drew it"
    echo "ok   $1: the exact preview where the drag drew it ($apart mm apart)"
  else
    echo "ok   $1: the exact preview replaced the proxy ($line)"
  fi
}

cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_component"}},
  {"cmd": "set_occurrence_transform", "occurrence": "Component1:1", "transform": {"translation": [100, 0, 0]}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [-100, 0], "width": 40, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"expect": {"body": "F2.b0", "volume": 8000, "tolerance": 1e-9}},
  {"expect": {"body": "F4.b0", "volume": 6000, "tolerance": 1e-9}},
  {"expect": {"body": "F6.b0", "volume": 8000, "tolerance": 1e-9}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Bodies/Body1 at" "the browser lists Body1"
ui_expect_log "Browser Root/Component1:1 at" "and Component1:1"
# The same rows however the Browser opens: folded by Collapse All, then
# the root's Bodies folder opened for Body1's row.
ui_expect_log "Browser opened " "the Browser laid out the design's rows"
ui_mark
ui_step "right-click the root's row"     ui_click_logged "Browser Root" 3
ui_step "choose Collapse All"            ui_menu_choose "Collapse All"
ui_expect_new "Browser collapsed all" "the Browser folded"
ui_mark
ui_step "open the root's Bodies"         ui_click_logged "Browser arrow Root/Bodies"
ui_expect_new "Browser Root/Bodies/Body1 at" "Body1's row in sight"
ui_wait_idle

echo "=== Move/Copy: Body1's X ring after a Z turn"
ui_mark
ui_step "right-click Body1's row"        ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Move/Copy Objects: 1 body [body F2.b0]" "Move/Copy on Body1"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
y_ring_after_quarter_turn "Move/Copy"
x_ring_after_z_turn "Move/Copy"
ui_wait_idle
exact_agrees "Move/Copy"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 bodies (Free Move)" "OK moves Body1 as the exact preview showed it" 30
ui_wait_idle

echo "=== Pose Component: Component1:1's X ring after a Z turn"
ui_mark
ui_step "click Component1:1"             ui_click_logged "Browser Root/Component1:1"
ui_expect_new "Selected: 1 component" "Component1:1 selected"
ui_mark
ui_step "Pose Component (search)"        ui_command "Pose Component"
ui_expect_new "Command Pose Component started" "Pose Component started"
ui_wait_idle
ui_expect_new "Preview Pose Component: ok" "previewed" 30
x_ring_after_z_turn "Pose Component"
ui_wait_idle
exact_agrees "Pose Component"
ui_focus_main
ui_mark
ui_step "Cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Pose Component cancelled" "Cancel leaves Component1:1 where it was"
ui_wait_idle

echo "=== Move Face: F6.b0's top, the X ring after a Z turn"
ui_step "fit (F6)"                       ui_key F6
ui_mark
ui_step "move face (search)"             ui_command "Move Face"
ui_expect_new "Command Move Face started" "Move Face started"
ui_expect_new "Pick places:" "it logs where its faces are"
ui_step "pick F6.b0's top"               ui_click_pick "face F6.b0/$TOP2"
ui_expect_log "Move Face Faces: 1 face [face $TOP2 of F6.b0]" "F6.b0's top picked"
ui_wait_idle
x_ring_after_z_turn "Move Face"
ui_wait_idle
ui_focus_main
ui_mark
ui_step "Cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Move Face cancelled" "Move Face cancelled"
ui_wait_idle

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
grep -qE "The document was read while a job computes it|OCCT view event failed" "$UI_LOG" &&
  ui_fail "the model or the view was used while a job computed"
[ -z "${UI_KEEP_WORK:-}" ] || cp "$UI_LOG" "$WORK/app.log"
ui_stop_app
ui_finish "Free Move rings after a turn"
