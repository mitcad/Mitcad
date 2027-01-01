#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowSection.cpp
# check-all sources: app/framework/SectionWorker.cpp app/framework/SectionWorker.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/commands/InspectCommands.cpp tools/cli
# check-all sources: app/framework/SectionPreview.cpp app/framework/SectionPreview.hpp
# check-all sources: app/view/SectionHatch.cpp app/OcctViewer.cpp geometry/include/mitcad/geometry/shape.hpp
# Section Analysis' cut keeps up with a drag of its handles (mitcad#3662,
# GitHub mitcad/Mitcad#1255), in the Floating and the Docked layout, on
# three blocks that the plane x = 15 cuts (600 mm², 180 mm), with each
# view round made to wait 400 ms (MITCAD_TEST_SECTION_DELAY_MS) so that a
# drag moves the plane many times while one round runs:
#   - While the Distance arrow is held and moved, the round that runs is
#     not stopped by the newer planes: it lands and is shown as a frame of
#     the drag, and the newest plane is cut next ("drag frame" latency
#     lines, the second one with the time since the first); no round is
#     superseded while the drag goes on, and the panel's numbers are not
#     measured behind a round of a plane the drag has passed.
#   - When the arrow is let go, the view shows the cut at the Distance
#     dragged to (its "view shown" latency line), and the panel's Section
#     area and Outline length come after it; the same Distance typed gives
#     the same plane and the same numbers.
#   - The Angle ring (an axis picked) moves the plane the same way: the
#     view ends at the plane dragged to, the numbers after it.
#   - Escape right after a drag, while its last round still runs: the
#     panel closes, the blocks are whole again and nothing of the drag's
#     rounds is shown after it.
#   - The handoff when the handle is let go (mitcad#4530): no frame of a
#     plane the drag had passed is drawn after the drag ended (its round
#     gives way to the plane dragged to, or its result is not drawn, also
#     when it lands before the panel's answer for that plane, mitcad#5028;
#     each such order on its own: ui-section-drag-release-test.sh), and
#     no frame of a section round makes the view mesh a face itself on the
#     UI thread ("0 faces meshed on the UI thread").
#   - Many bodies (48 blocks in 6 columns along X and 8 rows along Y, cut
#     at x = 7 through a column of 8: 640 mm², 288 mm; Floating; the view
#     zoomed out until the arrow is clear of the floating rows): three drags of the
#     Distance arrow back and forth across them each end at the plane
#     dragged to with its numbers after the view, with the same handoff, and
#     while the arrow is held the view follows it to every plane although a
#     cut runs (mitcad#8164: the stand-in, which the drags above keep off to
#     look at the rounds' own frames: MITCAD_TEST_SECTION_STAND_IN_MS);
#     the app's resident memory after the third settled cut is within
#     100 MB of that after the first, and Escape leaves the blocks whole.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-section-drag-follow-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-section-drag-follow.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Three blocks 30 x 20 x 10 at y = 0, 30 and 60: any plane x = 0..30 cuts
# each across, 200 mm² and 60 mm apiece.
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 30], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [0, 60], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF

# since: the log since the mark.
since() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# hold_and_move "Manipulator ..." steps dx dy: presses the handle where it
# was logged and moves the pointer by dx, dy pixels per step, 0.1 s apart,
# still held; let_go releases it.
hold_and_move() {
  local fx fy i
  read -r fx fy <<< "$(ui_logged_at "$1")"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in $(seq 1 "$2"); do
    xdotool mousemove $((fx + $3 * i)) $((fy + $4 * i))
    sleep 0.1
  done
}
let_go() { xdotool mouseup 1; }

# ends_at_dragged_plane "what": once the app is idle after a drag, the last
# plane set is the one the view shows (its clips the last ready, its
# latency line logged), and the panel's numbers come after the view's
# update. Sets PLANE and NUMBERS.
ends_at_dragged_plane() {
  local ready shown measured
  ui_wait_idle
  ui_sync
  ui_wait_idle
  PLANE=$(since | sed -n 's/^Section analysis at \({"plane":.*}\)$/\1/p' | tail -1)
  [ -n "$PLANE" ] || ui_fail "$1: the drag did not move the plane"
  [ "$(since | sed -n 's/^Section view ready at \({"plane":.*}\): .*/\1/p' | tail -1)" = "$PLANE" ] ||
    ui_fail "$1: the view does not show the plane dragged to $PLANE"
  since | grep -qF "Section latency at $PLANE: view shown in " ||
    ui_fail "$1: no latency line of the view at the plane dragged to"
  ui_expect_new "Inspect Section Analysis: area " "$1: the panel's numbers" 10
  ready=$(since | grep -nF "Section view ready at $PLANE" | tail -1 | cut -d: -f1)
  measured=$(since | grep -n '^Inspect Section Analysis: area ' | tail -1 | cut -d: -f1)
  [ "$ready" -lt "$measured" ] || ui_fail "$1: the numbers came before the view at the plane dragged to"
  NUMBERS=$(since | grep '^Inspect Section Analysis: area ' | tail -1)
  shown=$(since | grep -c "^Section view ready at ")
  echo "ok   $1: the view ends at $PLANE ($shown frames shown), then $NUMBERS"
}

# after_release "what": after ends_at_dragged_plane (PLANE), the handoff
# when the handle was let go (mitcad#4530): once the drag ended, no frame of
# a plane it had passed is drawn, and no section frame made the view mesh
# a face on the UI thread.
after_release() {
  local ended
  ended=$(since | grep -nF "Panel Section Analysis: the section's drag ended" | tail -1 | cut -d: -f1)
  [ -n "$ended" ] || ui_fail "$1: the end of the drag was not logged"
  # Neither taken for the view nor drawn: a frame that landed before the
  # release may have waited for the model until after it (mitcad#7137).
  if since | tail -n +"$ended" | sed -nE 's/^Section (view ready|round view drawn) at (\{"plane":.*\}): .*/\2/p' |
    grep -vqF "$PLANE"; then
    ui_fail "$1: a plane the drag had passed was drawn after the drag ended"
  fi
  since | grep -qE '^Section round view drawn at .*: [1-9][0-9]* faces meshed on the UI thread$' &&
    ui_fail "$1: the view meshed faces of a section round on the UI thread"
  since | grep -qE '^Section round view drawn at .*: 0 faces meshed on the UI thread$' ||
    ui_fail "$1: no section round's frame drawn"
  if since | tail -n +"$ended" |
    grep -qE "^Section round view of a passed plane gives way|not drawn: the drag ended at a newer plane$"; then
    echo "ok   $1: a passed plane's round gave way to the plane dragged to"
  else
    echo "note: $1: no round of a passed plane ran when the drag ended"
  fi
}

# rss: the app's resident memory in kB.
rss() { awk '/^VmRSS:/ {print $2}' "/proc/$(ui_app_pid)/status"; }

# arrow_in_open_view "what": zooms out about the middle of the view, a notch
# at a time, until the Distance arrow lies at least 40 px below the floating
# rows (a press above that lands on the rows, and no drag starts).
arrow_in_open_view() {
  local ay rows n
  rows=$(sed -n 's/^Floating cards: .*floating rows bottom \([0-9]*\);.*/\1/p' "$UI_LOG" | tail -1)
  [ -n "$rows" ] || rows=$(sed -n 's/^View overlay insets [0-9]* \([0-9]*\) .*/\1/p' "$UI_LOG" | tail -1)
  [ -n "$rows" ] || rows=0
  for n in 1 2 3 4 5 6 7 8; do
    ay=$(sed -n 's/^Manipulator Section Analysis offset at [0-9]*,\([0-9]*\)$/\1/p' "$UI_LOG" | tail -1)
    [ -n "$ay" ] || ui_fail "$1: no place logged for the plane's arrow"
    if [ "$ay" -ge $((rows + 40)) ]; then
      echo "ok   $1: the plane's arrow at y $ay, below the floating rows ($rows) after $((n - 1)) zoom notch(es)"
      return 0
    fi
    ui_mark
    ui_step "zoom out a notch"             xdotool mousemove $(ui_view_at 50 50) click 5
    ui_sync
    ui_expect_new "Manipulator Section Analysis offset at" "$1: the arrow followed the camera"
    ui_wait_idle
  done
  ui_fail "$1: the plane's arrow stays under the floating rows after 8 zoom notches"
}

# many_bodies: 48 blocks 4 x 8 x 10 mm in 6 columns along X (5 mm apart,
# their faces at x = 0.5, 4.5, 5.5, ...: no whole millimetre the arrow
# stops at lies on one) and 8 rows along Y (10 mm apart): the same room as
# the three blocks (30 x 80 x 10 mm), so that the view fitted to them has
# the plane's arrow in the open view, not under the floating rows; drags
# of the Distance arrow back and forth across them, then Escape
# (Floating).
many_bodies() {
  local i j k first after followed
  echo "=== Section Analysis follows drags across many bodies"
  {
    echo "["
    k=0
    for i in 0 1 2 3 4 5; do
      for j in 0 1 2 3 4 5 6 7; do
        [ "$k" -eq 0 ] || echo ","
        echo "{\"cmd\": \"sketch.create\"},"
        echo "{\"cmd\": \"sketch.add_rectangle\", \"sketch\": \"F$((2 * k + 1))\", \"corner\": [$((5 * i)).5, $((10 * j))],"
        echo "  \"width\": 4, \"height\": 8},"
        echo "{\"cmd\": \"add_feature\", \"def\": {\"type\": \"extrude\","
        echo "  \"profiles\": [{\"sketch\": \"F$((2 * k + 1))\", \"region\": \"$R\"}],"
        echo "  \"extent\": {\"type\": \"distance\", \"distance\": 10}, \"operation\": \"new_body\"}}"
        k=$((k + 1))
      done
    done
    echo "]"
  } > "$WORK/many.json"
  "$CLI" run "$WORK/many.json" --save "$WORK/many.mitcad" > "$WORK/cli-many.log" 2>&1 ||
    { cat "$WORK/cli-many.log"; ui_fail "mitcad-cli (many bodies)"; }
  MITCAD_TEST_SECTION_DELAY_MS=400 ui_start_app --chrome=floating --open "$WORK/many.mitcad"
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Bodies shown: " "many bodies: the blocks shown"
  ui_mark
  ui_step "section analysis (search)"      ui_command "Section Analysis"
  ui_pick_origin_row YZ
  ui_expect_new "Section Analysis Faces/Plane: 1 plane [plane yz]" "many bodies: YZ picked"
  ui_step "7 along X"                      ui_type_in "Panel Section Analysis input offset" "7"
  ui_expect_new "Inspect Section Analysis: area 640, length 288" "many bodies: the second column cut" 10
  ui_wait_idle
  ui_expect_log "Manipulator Section Analysis offset at" "many bodies: the plane has its arrow"
  arrow_in_open_view "many bodies"
  for i in 1 2 3; do
    ui_mark
    if [ $((i % 2)) -eq 1 ]; then
      hold_and_move "Manipulator Section Analysis offset" 20 3 0
    else
      hold_and_move "Manipulator Section Analysis offset" 20 -3 0
    fi
    ui_sync
    followed=$(since | sed -n 's/^Section stand-in at \({"plane":.*}\): shown in .*/\1/p' | sort -u | wc -l)
    [ "$followed" -ge 3 ] ||
      ui_fail "many bodies, drag $i: the view followed the held arrow to $followed planes while a cut ran (at least 3 expected)"
    let_go
    ui_expect_new "Panel Section Analysis: the section's drag ended" "many bodies: drag $i ended"
    ends_at_dragged_plane "many bodies, drag $i"
    after_release "many bodies, drag $i"
    if [ "$i" -eq 1 ]; then
      first=$(rss)
    fi
  done
  after=$(rss)
  echo "     many bodies: resident memory ${first} kB after the first drag, ${after} kB after the third"
  [ $((after - first)) -le 102400 ] ||
    ui_fail "many bodies: the resident memory grew by $((after - first)) kB over two more drags"
  ui_mark
  ui_key Escape
  ui_expect_new "Command Section Analysis cancelled" "many bodies: the panel cancelled"
  ui_expect_new "Section caps: none" "many bodies: the blocks whole again"
  ui_wait_idle
  ui_crashed && ui_fail "many bodies: crashed after Escape"
  echo "ok   many bodies: three drags back and forth, the memory bounded, whole after Escape"
  ui_stop_app
}

# follow NAME [app arguments]: the drags in one layout.
follow() {
  local name=$1 frames distance before
  shift
  echo "=== Section Analysis follows a drag, $name"
  "$CLI" run "$WORK/model.json" --save "$WORK/blocks-$name.mitcad" > "$WORK/cli-$name.log" 2>&1 ||
    { cat "$WORK/cli-$name.log"; ui_fail "mitcad-cli"; }
  MITCAD_TEST_SECTION_DELAY_MS=400 MITCAD_TEST_SECTION_STAND_IN_MS=60000 ui_start_app "$@" --open "$WORK/blocks-$name.mitcad"
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Bodies shown: " "$name: the blocks shown"
  ui_mark
  ui_step "section analysis (search)"      ui_command "Section Analysis"
  ui_pick_origin_row YZ
  ui_expect_new "Section Analysis Faces/Plane: 1 plane [plane yz]" "$name: YZ picked"
  ui_step "15 along X"                     ui_type_in "Panel Section Analysis input offset" "15"
  ui_expect_new "Inspect Section Analysis: area 600, length 180" "$name: the blocks cut at x = 15" 10
  ui_wait_idle
  ui_expect_log "Manipulator Section Analysis offset at" "$name: the plane has its arrow"

  echo "--- $name: the Distance arrow held and moved"
  ui_mark
  hold_and_move "Manipulator Section Analysis offset" 30 2 0
  ui_sync
  frames=$(since | grep -c ': drag frame shown in ')
  since | grep -qF "Panel Section Analysis: the section follows the drag of offset" ||
    ui_fail "$name: the drag of the arrow was not taken as the section's"
  [ "$frames" -ge 2 ] ||
    ui_fail "$name: $frames frames of the drag shown while the arrow was held (at least 2 expected)"
  since | grep -qE ': drag frame shown in [0-9]+ ms \(.*\), [0-9]+ ms after the last frame$' ||
    ui_fail "$name: no drag frame with the time since the frame before it"
  since | grep -qF "Section round view left to land: the drag's newest plane is cut next" ||
    ui_fail "$name: no round was left to land for a newer plane"
  since | grep -q '^Section round view superseded$' &&
    ui_fail "$name: a round was stopped while the arrow was held"
  since | grep -q 'Section clips at .* on the UI thread' && ui_fail "$name: clipped on the UI thread during the drag"
  # No measurement starts while a round of a plane the drag has passed
  # runs: it would hold back the newest plane's round.
  since | awk '/^Section round view left to land/ { passed = 1 }
               /^Section view ready at / { passed = 0 }
               /^Computing section measure started$/ && passed { found = 1 }
               END { exit found ? 0 : 1 }' &&
    ui_fail "$name: a measurement started behind a round of a plane the drag had passed"
  echo "ok   $name: $frames frames of the drag shown while the arrow was held, no round stopped"
  let_go
  ui_expect_new "Manipulator Section Analysis offset dragged to" "$name: the arrow let go"
  ui_expect_new "Panel Section Analysis: the section's drag ended" "$name: the drag ended"
  ends_at_dragged_plane "$name, Distance"
  after_release "$name, Distance"
  local dragged=$PLANE dragged_numbers=$NUMBERS
  distance=$(since | sed -n 's/^Section Analysis Distance: \(.*\) = .*/\1/p' | tail -1)
  [ -n "$distance" ] || ui_fail "$name: no Distance logged for the drag"

  echo "--- $name: the same Distance typed"
  ui_mark
  ui_step "type $distance"                 ui_type_in "Panel Section Analysis input offset" "$distance"
  ui_expect_new "Inspect Section Analysis: area " "$name: measured again" 10
  ui_wait_idle
  before=$(since | sed -n 's/^Section analysis at \({"plane":.*}\)$/\1/p' | tail -1)
  [ -z "$before" ] || [ "$before" = "$dragged" ] ||
    ui_fail "$name: the typed Distance cuts at $before, the drag at $dragged"
  [ "$(since | grep '^Inspect Section Analysis: area ' | tail -1)" = "$dragged_numbers" ] ||
    ui_fail "$name: typed: $(since | grep '^Inspect Section Analysis: area ' | tail -1), dragged: $dragged_numbers"
  echo "ok   $name: the typed Distance $distance gives the drag's plane and numbers"

  echo "--- $name: the Angle ring"
  ui_step "the Axis input"                 ui_click_logged "Panel Section Analysis input axis"
  ui_pick_origin_row Z
  ui_expect_log "Section Analysis Axis: 1 axis [axis z]" "$name: Z the axis"
  ui_expect_log "Manipulator Section Analysis angle at" "$name: a ring about the axis"
  ui_wait_idle
  ui_mark
  hold_and_move "Manipulator Section Analysis angle" 12 0 2
  ui_sync
  since | grep -qF "Panel Section Analysis: the section follows the drag of angle" ||
    ui_fail "$name: the drag of the ring was not taken as the section's"
  let_go
  ui_expect_new "Manipulator Section Analysis angle dragged to" "$name: the ring let go"
  # It fails when no new plane came: a ring that turns nothing.
  ends_at_dragged_plane "$name, Angle"
  after_release "$name, Angle"

  echo "--- $name: Escape while the drag's last round runs"
  ui_wait_idle
  ui_mark
  hold_and_move "Manipulator Section Analysis offset" 6 -2 0
  let_go
  ui_key Escape
  ui_expect_new "Command Section Analysis cancelled" "$name: the panel cancelled"
  ui_expect_new "Section caps: none" "$name: the blocks whole again"
  ui_wait_idle
  ui_sync
  ui_crashed && ui_fail "$name: crashed after Escape"
  local cancelled
  cancelled=$(since | grep -n "Command Section Analysis cancelled" | head -1 | cut -d: -f1)
  since | tail -n +"$cancelled" | grep -q '^Section view ready at ' &&
    ui_fail "$name: a round of the drag was shown after Escape"
  since | tail -n +"$cancelled" | grep -q '^Inspect Section Analysis: area ' &&
    ui_fail "$name: the drag's plane was measured after Escape"
  echo "ok   $name: nothing of the drag shown after Escape"
  ui_stop_app
}

ui_start_display
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  follow "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  follow "Docked" --chrome=docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  many_bodies
fi
ui_finish "UI Section Analysis follows a drag"
