#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSessionProxy.cpp app/framework/DragProxy.cpp
# check-all sources: app/commands/MoveCommands.cpp app/commands/MoveDragMotion.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp app/OcctViewer.cpp
# check-all sources: app/framework/DisplayMeshes.cpp geometry/src/transform.cpp core/model/src/features/moves.rs
# check-all sources: tools/cli
# check-all alone: a proxy update has a limit of 5 ms at the median
# Move/Copy's drags (mitcad#838) through the real UI, with held drags of its
# handles: 180 mouse moves 16 ms apart (xdotool on the hidden Xvfb
# display), a short pause half-way, then the release. On a design mitcad-cli
# makes: Body1 (F2.b0), a cylinder of 30 mm diameter, 20 high, in the root
# (curved faces), and Component1:1 (O1), a 30 x 20 x 10 block 60 mm along X.
#   - Body1's X arrow dragged: the body follows the handle at once ("Drag
#     proxy Move/Copy: shown for tx"), with no model preview per move
#     (only when the pointer rests or the button goes up); the exact
#     preview of the last value replaces it after the release; the moved
#     body is drawn from the meshes it had (no face meshed again for the
#     preview nor for OK), and OK moves it by the last value.
#   - Body1's Z ring dragged: the same for a turn.
#   - Component1:1's Z arrow dragged: its body follows, only placed
#     elsewhere in the view (its drawn objects kept: "0 new, 1 placed"),
#     and OK moves the component.
#   - Pegs:1 (O2), a larger component with many curved faces (8 x 8 pegs),
#     turned by Rotate's ring about the Z axis (the case of GitHub #43):
#     its bodies follow the ring at once, only placed elsewhere, about the
#     axis the model turns them about (the preview's `motion`); the exact
#     preview of the last angle replaces them where the proxy drew them
#     (within 0.000001 mm), and OK turns the component.
#   - Pegs:1 moved by Point to Position's X arrow, a peg's top rim (its
#     centre, where Pegs:1 places it) as its point: the same, from the
#     point the model resolved. Point to Point has no value to drag.
#   - Rig:1 (O3), two bodies and two more in Arm:1 in it, beside Frame:1
#     (O5), whose four stay, dragged by Free Move's Y arrow and cancelled
#     (mitcad#8055): the four follow, the exact preview agrees, and Cancel
#     puts them back.
# In every drag the view is given the moved bodies alone after the first
# frame, and the middle of what moves is not worked out again at each step.
# Each drag's line is printed: the moves that reached the handle and the
# rests the app logged, inputs (snapped values), proxy updates, exact
# previews while held, frames drawn and the time held. How many moves
# arrive is the machine's (drag_summary): the test checks what the app
# does with them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-drag-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-move-drag.XXXXXX") || exit 2
# UI_KEEP_WORK=1 keeps the design and the application's log.
trap 'ui_cleanup; [ -n "${UI_KEEP_WORK:-}" ] || rm -rf "$WORK"' EXIT
FILE=$WORK/design.mitcad
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
export MITCAD_LOG_TIMING=1
export MITCAD_MESH_TRACE=1

# new_line "regex": the first line since the mark that matches.
new_line() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -m1 -E -- "$1"; }

# held_drag "logged text" dx dy: a held left drag from the last "<text> at
# x,y" by (dx, dy) pixels in 180 moves 16 ms apart, six ticks' pause
# half-way (shorter than the rest that asks for an exact preview), then the
# release.
held_drag() {
  local fx fy i steps=180 args=()
  read -r fx fy <<< "$(ui_logged_at "$1")"
  PRESSED_AT="$fx $fy" RELEASED_AT="$((fx + $2)) $((fy + $3))"
  ui_apart "$fx" "$fy"
  args=(mousemove "$fx" "$fy" mousedown 1)
  for ((i = 1; i <= steps; i++)); do
    [ "$i" = $((steps / 2)) ] && args+=(sleep 0.096)
    args+=(mousemove $((fx + $2 * i / steps)) $((fy + $3 * i / steps)) sleep 0.016)
  done
  xdotool "${args[@]}" mouseup 1
}

# ring_drag key degrees: a held drag of a ring's knob (the last "Manipulator
# Move/Copy <key> at") that turns it by about that many degrees on the
# screen about its logged centre, the pointer as far from the centre as the
# knob. Computed from the logged places, not a fixed offset: a fixed offset
# ended at the centre, where the way is undefined, once Free Move's rings
# grew (mitcad#1581, mitcad#1593). The chord stays well away from the
# centre (cos(degrees/2) of the knob's distance).
ring_drag() {
  local kx ky cx cy d
  read -r kx ky <<< "$(ui_logged_at "Manipulator Move/Copy $1")"
  read -r cx cy <<< "$(ui_logged_at "Ring centre Move/Copy $1")"
  d=$(awk -v kx="$kx" -v ky="$ky" -v cx="$cx" -v cy="$cy" -v deg="$2" 'BEGIN {
    a = deg * atan2(1, 1) / 45; x = kx - cx; y = ky - cy
    if (x * x + y * y < 400) exit 1
    printf "%d %d\n", x * cos(a) - y * sin(a) - x, x * sin(a) + y * cos(a) - y }') ||
    ui_fail "the $1 ring's knob ($kx $ky) lies within 20 px of its centre ($cx $cy)"
  held_drag "Manipulator Move/Copy $1" $d
}

# drag_summary label key moved: checks and prints the drag's line; `moved`:
# how many bodies the drag moves.
#
# How many of the 180 moves reach the handle, and how often the pointer
# rests between them, is the machine's, not the app's (mitcad#1457,
# mitcad#1459): Qt merges the motion events queued while a frame is drawn,
# so the handle gets about one move a frame, and with frames of 200 to
# 300 ms (Mesa's software renderer beside other UI tests and CPU load) the
# value may stay unchanged for longer than the rest that asks for an exact
# preview. So the drag is checked by what the app does with the moves it
# gets:
#   - every value the handle snapped to reaches the command, and the
#     bodies are drawn at each (by the proxy, or by the exact preview when
#     the value is the one it shows), cheaply;
#   - an exact preview while the button is held answers a rest the app
#     logged (at least its 250 ms, less the 5 % its coarse timer may fire
#     early): no more previews than rests;
#   - the handle ends where the pointer was released: an arrow by as much
#     along its line as the pointer went (within half a step), a ring's
#     knob the way the pointer is from its centre.
drag_summary() {
  local line inputs proxies exacts update_ms feedback moves semantic drawn followed rests short
  ui_expect_new " proxy updates (every " "$1: the drag's counts logged" 20 > /dev/null
  line=$(new_line "Drag proxy Move/Copy $2: [0-9]+ inputs, ")
  [[ $line =~ :\ ([0-9]+)\ inputs,\ ([0-9]+)\ proxy\ updates.*,\ ([0-9]+)\ exact\ previews.*proxy\ update\ ([0-9.]+)\ ms\ median ]] ||
    ui_fail "$1: drag line not understood: $line"
  inputs=${BASH_REMATCH[1]} proxies=${BASH_REMATCH[2]} exacts=${BASH_REMATCH[3]} update_ms=${BASH_REMATCH[4]}
  # The handle's own counts (MITCAD_LOG_TIMING): the moves it got while
  # held and the snapped values they changed to.
  feedback=$(new_line "Manipulator feedback Move/Copy $2: ")
  [[ $feedback =~ moves=([0-9]+)\ semantic=([0-9]+) ]] || ui_fail "$1: the handle's counts not logged: $feedback"
  moves=${BASH_REMATCH[1]} semantic=${BASH_REMATCH[2]}
  # The drag's lines up to the release.
  drawn=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed "\#^Manipulator Move/Copy $2 dragged to #q")
  # The values the bodies were drawn at, in turn: the proxy's, or the
  # exact preview's when it showed the value dragged to. A redraw at the
  # same value (an exact preview arriving re-bases the proxy) is not a new
  # one.
  followed=$(awk -v prefix="Drag proxy Move/Copy $2: " '
    function at(v) { if (v != last) { n++; last = v } }
    index($0, prefix) == 1 && / over the exact / {
      v = substr($0, length(prefix) + 1); sub(/ over the exact .*/, "", v); at(v)
    }
    /^Drag proxy Move\/Copy: (hidden|not shown): the exact preview shows / { v = $0; sub(/.* shows /, "", v); at(v) }
    END { print n + 0 }' <<< "$drawn")
  # The rests the app logged, and those shorter than a rest.
  read -r rests short <<< "$(awk -v prefix="Drag proxy Move/Copy $2: the pointer rested " '
    index($0, prefix) == 1 {
      n++
      r = $0; sub(/^.* rested /, "", r); sub(/ ms .*/, "", r)
      t = $0; sub(/^.*\(a rest: /, "", t); sub(/ ms\)$/, "", t)
      if (r + 0 < 0.95 * t - 1) s++
    }
    END { print n + 0, s + 0 }' <<< "$drawn")"
  echo "Drag $1: ${moves} moves reached the handle, ${rests} rests; ${line#*: }"
  # A drag through values, not a jump to the last one.
  [ "$inputs" -ge 3 ] || ui_fail "$1: only $inputs inputs delivered ($moves moves reached the handle)"
  [ "$inputs" -eq "$semantic" ] ||
    ui_fail "$1: the handle snapped to $semantic values, but $inputs reached the command"
  [ "$followed" -eq "$inputs" ] || ui_fail "$1: the bodies were drawn at $followed of the $inputs values dragged to"
  awk -v ms="$update_ms" 'BEGIN { exit !(ms <= 5) }' || ui_fail "$1: a proxy update took $update_ms ms (median)"
  [ "$short" -eq 0 ] || ui_fail "$1: $short of the $rests logged rests were shorter than a rest"
  [ "$exacts" -le "$rests" ] ||
    ui_fail "$1: $exacts exact previews while the button was held, but the pointer rested $rests times"
  handle_ends "$1" "$2"
  echo "ok   $1: each of the $inputs values reached the command and was drawn; $exacts exact previews for $rests rests"
  # The work of a step (mitcad#8055), counted: after its first frame the drag
  # gives the view the $3 moved bodies alone; an exact preview while held
  # shows the whole list again, and the next frame starts from it. The middle
  # of what moves, which the handles stand on, is worked out once for the
  # drag and again for an exact preview, not for each handle at each step.
  local posed whole middles
  posed=$(grep -cE "^Timing display: [0-9.]+ ms, [0-9]+ bodies, 0 new, [0-9]+ placed, $3 given\$" <<< "$drawn" || true)
  whole=$(grep -E "^Timing display: [0-9.]+ ms, [0-9]+ bodies, " <<< "$drawn" | grep -vc " given\$" || true)
  middles=$(grep -c "^Timing moved middle: " <<< "$drawn" || true)
  [ "$whole" -le $((1 + 3 * exacts)) ] ||
    ui_fail "$1: the view was given the whole list $whole times in $proxies proxy updates and $exacts exact previews"
  [ $((posed + whole)) -ge "$proxies" ] ||
    ui_fail "$1: only $posed of $proxies proxy updates gave the view the $3 moved bodies alone ($whole the whole list)"
  [ "$middles" -le $((2 + 8 * exacts)) ] ||
    ui_fail "$1: the middle of what moves was worked out $middles times in $inputs steps"
  echo "ok   $1: $posed updates gave the view $3 moved bodies alone, $whole the whole list; the middle worked out $middles times"
}

# handle_ends label key: the handle ends where the pointer was released
# (PRESSED_AT, RELEASED_AT from held_drag): none of the last moves lost.
handle_ends() {
  local end centre step value from
  end=$(ui_logged_at "Manipulator Move/Copy $2")
  if grep -qF "Ring centre Move/Copy $2 at " "$UI_LOG"; then
    centre=$(ui_logged_at "Ring centre Move/Copy $2")
    # The knob turned as far as the pointer about the centre: the same
    # way from it, within the knob's degree and the pixels' rounding.
    awk -v c="$centre" -v k="$end" -v p="$RELEASED_AT" 'BEGIN {
      split(c, C, " "); split(k, K, " "); split(p, P, " ")
      kx = K[1] - C[1]; ky = K[2] - C[2]; px = P[1] - C[1]; py = P[2] - C[2]
      a = atan2(kx * py - ky * px, kx * px + ky * py) * 45 / atan2(1, 1)
      if (a < 0) a = -a
      printf "%.1f\n", a
      exit !(a <= 5) }' > "$WORK/angle" ||
      ui_fail "$1: the knob ends $(cat "$WORK/angle") degrees from the way the pointer was released (centre $centre, knob $end, pointer $RELEASED_AT)"
    echo "ok   $1: the knob ends the way the pointer was released ($(cat "$WORK/angle") degrees apart)"
    return
  fi
  # An arrow moves along its own line: as far along it as the pointer
  # went, within half a step's pixels and their rounding.
  step=$(new_line "Manipulator Move/Copy $2 drag step " | sed 's/.* drag step \([0-9.e-]*\) .*/\1/')
  value=$(new_line "Manipulator Move/Copy $2 dragged to " | sed 's/.* dragged to //')
  from=$(new_line "Drag proxy Move/Copy: shown for $2 " | sed 's/.*(the exact preview at \([-0-9.e]*\) .*/\1/')
  awk -v s="$PRESSED_AT" -v e="$end" -v p="$RELEASED_AT" -v step="$step" -v value="$value" -v from="$from" 'BEGIN {
    split(s, S, " "); split(e, E, " "); split(p, P, " ")
    ax = E[1] - S[1]; ay = E[2] - S[2]; mx = P[1] - S[1]; my = P[2] - S[2]
    moved = sqrt(ax * ax + ay * ay)
    if (moved < 1) { print "the arrow did not move"; exit 1 }
    along = (mx * ax + my * ay) / moved
    d = value - from; if (d < 0) d = -d
    tolerance = (d > 0 ? step * moved / d / 2 : 0) + 1.5
    printf "%.1f px along it, the arrow %.1f px (within %.1f)\n", along, moved, tolerance
    exit !(along - moved <= tolerance && moved - along <= tolerance) }' > "$WORK/along" ||
    ui_fail "$1: the arrow does not end where the pointer was released: $(cat "$WORK/along")"
  echo "ok   $1: the arrow ends where the pointer was released: the pointer went $(cat "$WORK/along")"
}

# no_meshing label: the last display meshing since the mark of each tier
# made no face anew (the moved bodies kept their meshes).
no_meshing() {
  local line
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "Mesh trace .* $2: " | tail -1)
  [ -n "$line" ] || ui_fail "$1: no $2 display meshing logged"
  [[ $line =~ bodies\ ready,\ 0\ meshed ]] || ui_fail "$1: faces meshed again: $line"
  echo "ok   $1: nothing meshed again (${line#*: })"
}

# exact_replaces label key [value]: the exact preview of the last value
# (value: its text, "48 mm") replaced the provisional motion after the
# release; or it showed that value already when the button went up (the
# proxy hidden for it: an exact preview after a rest, or a ring's value
# back at the one previewed), so that nothing provisional was left. Sets
# REPLACED when it replaced the proxy after the release.
exact_replaces() {
  local last
  REPLACED=""
  last=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed "\#^Manipulator Move/Copy $2 dragged to #q" |
    grep -E "^Drag proxy Move/Copy: (shown for |hidden: )" | tail -1)
  if [[ $last == "Drag proxy Move/Copy: hidden: the exact preview shows "* ]]; then
    [ -z "${3:-}" ] || [ "${last##* shows }" = "$3" ] ||
      ui_fail "$1: the exact preview showed ${last##* shows } at the release, not $3"
    echo "ok   $1: the exact preview showed the last value (${last##* shows }) when the button went up"
    return
  fi
  ui_expect_new "Drag proxy Move/Copy: the exact preview of ${3:+$3 replaced it }" \
    "$1: the exact preview of the last value ${3:+$3 }replaces it" 30
  REPLACED=1
}

# exact_agrees label key: the exact preview of the last value replaced the
# provisional motion where the motion drew the first moved body.
exact_agrees() {
  local line apart
  exact_replaces "$1" "$2"
  if [ -z "$REPLACED" ]; then
    echo "ok   $1: no proxy left to compare with the exact preview"
    return
  fi
  line=$(new_line "Drag proxy Move/Copy: the exact preview of .* replaced it ")
  [[ $line =~ ,\ ([0-9.]+)\ mm\ from\ the\ proxy$ ]] || ui_fail "$1: no distance from the proxy: $line"
  apart=${BASH_REMATCH[1]}
  awk -v d="$apart" 'BEGIN { exit !(d <= 0.000001) }' ||
    ui_fail "$1: the exact preview draws the body $apart mm from where the proxy drew it"
  echo "ok   $1: the exact preview where the proxy drew it ($apart mm apart)"
}

# only_placed label: a drawing of the drag kept every body's drawn objects
# and only placed them elsewhere.
only_placed() {
  local line
  ui_expect_new " placed" "$1: bodies only placed elsewhere" 20
  line=$(new_line "Timing display: .*, 0 new, [0-9]+ placed")
  [ -n "$line" ] || ui_fail "$1: the bodies were drawn anew: $(new_line "Timing display: ")"
  echo "ok   $1: ${line#*: }"
}

# Pegs: one body with many curved faces, in the component Pegs: a plate
# (Sketch F5, extruded 4 mm: F6.b0) with 8 x 8 pegs 8 mm across, 12 mm
# apart (Sketch F7, extruded 30 mm and joined to the plate: F8). One body
# keeps the browser short; the rows the test clicks are made the same
# however it opens by Collapse All and the Bodies folder opened (below). A
# circle takes two ids (its centre point too), so the k-th circle's region
# is r{c(2k-1)}.
PEG_CIRCLES="" PEG_PROFILES=""
for ((i = 0; i < 8; i++)); do
  for ((j = 0; j < 8; j++)); do
    PEG_CIRCLES+="  {\"cmd\": \"sketch.add_circle\", \"sketch\": \"F7\", \"center\": [$((i * 12)), $((j * 12))], \"diameter\": 8},"
    PEG_PROFILES+="${PEG_PROFILES:+, }{\"sketch\": \"F7\", \"region\": \"r{c$((2 * (i * 8 + j) + 1))}\"}"
  done
done

# rods sketch "x, y"...: the commands of a sketch with a circle at each place,
# extruded to a body each. Rig:1 (O3) has two, and Arm:1 in it two more, which
# move with it; Frame:1's four stay (mitcad#8055).
rods() {
  local sketch=$1 at n=1 circles="" profiles=""
  shift
  for at in "$@"; do
    circles+="{\"cmd\": \"sketch.add_circle\", \"sketch\": \"$sketch\", \"center\": [$at], \"diameter\": 10}, "
    profiles+="${profiles:+, }{\"sketch\": \"$sketch\", \"region\": \"r{c$n}\"}"
    n=$((n + 2))
  done
  echo "{\"cmd\": \"sketch.create\"}, $circles{\"cmd\": \"add_feature\", \"def\": {\"type\": \"extrude\", \"profiles\": [$profiles], \"extent\": {\"type\": \"distance\", \"distance\": 12}, \"operation\": \"new_body\"}}"
}

cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_component"}},
  {"cmd": "set_occurrence_transform", "occurrence": "Component1:1", "transform": {"translation": [60, 0, 0]}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Pegs", "transform": {"translation": [0, 120, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [-8, -8], "width": 100, "height": 100},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 4}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
$PEG_CIRCLES
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [$PEG_PROFILES],
    "extent": {"type": "distance", "distance": 30}, "operation": "join", "participants": ["F6.b0"]}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Rig", "transform": {"translation": [-60, 40, 0]}},
  $(rods F9 "0, 0" "14, 0"),
  {"cmd": "create_component", "name": "Arm", "transform": {"translation": [0, 16, 0]}},
  $(rods F11 "0, 0" "14, 0"),
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Frame", "transform": {"translation": [-60, 90, 0]}},
  $(rods F13 "0, 0" "14, 0" "0, 14" "14, 14"),
  {"cmd": "activate_component", "component": "Root"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Bodies/Body1 at" "the browser lists Body1"
ui_expect_log "Browser Root/Component1:1 at" "and Component1:1"
# The Browser opens folded or expanded as its height takes the rows: each
# component's own Origin folder (mitcad#3322) made this design's rows too
# many for the test screen. So the same rows either way: folded by
# Collapse All, then the root's Bodies folder opened for Body1's row.
ui_expect_log "Browser opened " "the Browser laid out the design's rows"
ui_mark
ui_step "right-click the root's row"     ui_click_logged "Browser Root" 3
ui_step "choose Collapse All"            ui_menu_choose "Collapse All"
ui_expect_new "Browser collapsed all" "the Browser folded"
ui_mark
ui_step "open the root's Bodies"         ui_click_logged "Browser arrow Root/Bodies"
ui_expect_new "Browser Root/Bodies/Body1 at" "Body1's row in sight"
ui_wait_idle

echo "=== Body1's X arrow"
ui_mark
ui_step "right-click Body1's row"        ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Move/Copy Objects: 1 body [body F2.b0]" "Move/Copy on Body1"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
ui_expect_log "Manipulator Move/Copy tx at " "the X arrow" > /dev/null
ui_focus_main
ui_mark
held_drag "Manipulator Move/Copy tx" 120 0
ui_expect_new "Manipulator Move/Copy tx dragged to " "released" 20
value=$(new_line "Manipulator Move/Copy tx dragged to " | sed 's/.* dragged to //')
drag_summary "X arrow" tx 1
# The blue highlight goes with the body, not drawn again at each step.
ui_expect_new "View selection shadows moved: " "the body's highlight moves with it"
ui_expect_new "Drag proxy Move/Copy: shown for tx " "the body follows the arrow"
line=$(new_line "Drag proxy Move/Copy: shown for tx ")
[[ $line =~ at\ [0-9.-]+,0\.000,10\.000$ ]] || ui_fail "the body is not shown along X from its place: $line"
ui_wait_idle
exact_replaces "X arrow" tx "$value mm"
no_meshing "the exact preview" interactive
ui_focus_main
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 bodies (Free Move)" "OK moves Body1" 30
ui_wait_idle
no_meshing "the move" final
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Drag proxy Move/Copy: shown" && ui_fail "a proxy after OK"

echo "=== Body1's Z ring"
ui_mark
ui_step "right-click Body1's row"        ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Move/Copy Objects: 1 body [body F2.b0]" "Move/Copy on Body1 again"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
ui_expect_log "Manipulator Move/Copy rz at " "the Z ring" > /dev/null
ui_focus_main
ui_mark
# Along the ring, a sixth of a turn from the knob about the ring's centre
# as the screen shows it: the angle changes whichever way the ring is seen
# and however large it is drawn.
ring_drag rz 60
ui_expect_new "Manipulator Move/Copy rz dragged to " "released" 20
drag_summary "Z ring" rz 1
ui_expect_new "Drag proxy Move/Copy: shown for rz " "the body turns with the ring"
ui_wait_idle
exact_replaces "Z ring" rz
no_meshing "the turned preview" interactive
ui_focus_main
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 bodies (Free Move)" "OK turns Body1" 30
ui_wait_idle
no_meshing "the turn" final

echo "=== Component1:1's Z arrow"
ui_mark
ui_step "click Component1:1"             ui_click_logged "Browser Root/Component1:1"
ui_expect_new "Selected: 1 component" "Component1:1 selected"
ui_mark
ui_step "right-click Component1:1"       ui_click_logged "Browser Root/Component1:1" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Panel Move/Copy choices: move_type=components" "moving the component"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
ui_expect_log "Manipulator Move/Copy tz at " "the Z arrow" > /dev/null
ui_focus_main
ui_mark
held_drag "Manipulator Move/Copy tz" 0 -80
ui_expect_new "Manipulator Move/Copy tz dragged to " "released" 20
drag_summary "component's Z arrow" tz 1
ui_expect_new "Drag proxy Move/Copy: shown for tz " "the component's body follows the arrow"
line=$(new_line "Drag proxy Move/Copy: shown for tz ")
[[ $line =~ at\ 75\.000,10\.000,[0-9.-]+$ ]] || ui_fail "the component's body is not shown along Z from its place: $line"
# Only placed elsewhere: its drawn objects kept and moved.
ui_expect_new " 0 new, 1 placed" "the body's drawn objects only placed elsewhere"
ui_wait_idle
exact_replaces "component's Z arrow" tz
ui_focus_main
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 components (" "OK moves Component1:1" 30
ui_wait_idle

echo "=== Pegs:1 turned by Rotate's ring"
ui_mark
ui_step "click Pegs:1"                   ui_click_logged "Browser Root/Pegs:1"
ui_expect_new "Selected: 1 component" "Pegs:1 selected"
ui_mark
ui_step "right-click Pegs:1"             ui_click_logged "Browser Root/Pegs:1" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Panel Move/Copy choices: move_type=components" "moving the component"
ui_wait_idle
ui_step "Rotate"                         ui_choose "Panel Move/Copy input type" 2
ui_expect_new "Move/Copy: Move Type = Rotate" "Rotate"
ui_show_origin
ui_step "pick the Z axis"                ui_click_logged "Datum z"
ui_expect_new "Move/Copy Axis: 1 axis [axis z]" "about the Z axis"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
ui_expect_log "Manipulator Move/Copy angle at " "the ring" > /dev/null
ui_focus_main
ui_mark
ring_drag angle 60
ui_expect_new "Manipulator Move/Copy angle dragged to " "released" 20
drag_summary "Rotate's ring" angle 1
ui_expect_new "Drag proxy Move/Copy: shown for angle " "the component turns with the ring"
only_placed "Rotate's ring"
ui_wait_idle
exact_agrees "Rotate's ring" angle
ui_focus_main
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 components (Rotate)" "OK turns Pegs:1" 30
ui_wait_idle

echo "=== Pegs:1 moved by Point to Position's X arrow"
ui_mark
ui_step "click Pegs:1"                   ui_click_logged "Browser Root/Pegs:1"
ui_expect_new "Selected: 1 component" "Pegs:1 selected"
ui_mark
ui_step "right-click Pegs:1"             ui_click_logged "Browser Root/Pegs:1" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Panel Move/Copy choices: move_type=components" "moving the component"
ui_wait_idle
ui_step "Point to Position"              ui_choose "Panel Move/Copy input type" 4
ui_expect_new "Move/Copy: Move Type = Point to Position" "Point to Position"
ui_step "the Point input"                ui_click_logged "Panel Move/Copy input point"
ui_expect_new "Pick places:" "the places of the picks logged"
ui_sync
ui_step "pick a peg's top rim"          ui_click_pick "/E{F8:end(r{c"
ui_expect_new "Move/Copy Point: 1 edge" "a peg's circle (its centre) as the point"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
ui_expect_log "Manipulator Move/Copy px at " "the X arrow" > /dev/null
ui_focus_main
ui_mark
held_drag "Manipulator Move/Copy px" 120 0
ui_expect_new "Manipulator Move/Copy px dragged to " "released" 20
drag_summary "Point to Position's X arrow" px 1
ui_expect_new "Drag proxy Move/Copy: shown for px " "the component follows the arrow"
only_placed "Point to Position's X arrow"
ui_wait_idle
exact_agrees "Point to Position's X arrow" px
ui_focus_main
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 components (Point to Position)" "OK moves Pegs:1" 30
ui_wait_idle
echo "=== Rig:1, a nested component of several bodies, beside a frame that stays"
ui_mark
ui_step "click Rig:1"                    ui_click_logged "Browser Root/Rig:1"
ui_expect_new "Selected: 1 component" "Rig:1 selected"
ui_mark
ui_step "right-click Rig:1"              ui_click_logged "Browser Root/Rig:1" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Panel Move/Copy choices: move_type=components" "moving the component"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
ui_expect_log "Manipulator Move/Copy ty at " "the Y arrow" > /dev/null
ui_focus_main
ui_mark
held_drag "Manipulator Move/Copy ty" 120 0
ui_expect_new "Manipulator Move/Copy ty dragged to " "released" 20
drag_summary "nested component's Y arrow" ty 4
ui_expect_new "Drag proxy Move/Copy: shown for ty " "its bodies and Arm:1's follow the arrow"
ui_wait_idle
exact_agrees "nested component's Y arrow" ty
ui_focus_main
ui_mark
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Move/Copy cancelled" "Esc cancels the move"
ui_wait_idle
ui_sync
# The four bodies back where the design has them, nothing drawn anew.
[ -n "$(new_line '^Timing display: [0-9.]+ ms, 11 bodies, 0 new, 4 placed$')" ] ||
  ui_fail "Cancel did not put the 4 moved bodies back: $(new_line '^Timing display: ')"
echo "ok   Cancel puts the 4 moved bodies back"

grep -q "faces that could not be meshed" "$UI_LOG" && ui_fail "faces failed to mesh"
grep -qE "The document was read while a job computes it|OCCT view event failed" "$UI_LOG" &&
  ui_fail "the model or the view was used while a job computed"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
[ -z "${UI_KEEP_WORK:-}" ] || cp "$UI_LOG" "$WORK/app.log"
ui_stop_app
ui_finish "Move/Copy drags"
