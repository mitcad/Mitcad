#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowSection.cpp
# check-all sources: app/framework/SectionWorker.cpp app/framework/SectionWorker.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/commands/InspectCommands.cpp tools/cli
# Section Analysis: a round that lands between the release of the Distance
# arrow and the panel's answer for the plane it was let go at (mitcad#7137),
# as on a slow machine. Three blocks that the plane x = 15 cuts (600 mm²,
# 180 mm); each view round waits 1.5 s before it clips
# (MITCAD_TEST_SECTION_DELAY_MS) and the panel's answers come 2.5 s after
# the drag moved or ended (MITCAD_TEST_SECTION_ANSWER_DELAY_MS), so the
# round that runs at the release lands about a second before the answer:
#   - The answer fails (the first release's, MITCAD_TEST_SECTION_ANSWER_FAILS):
#     the round is not drawn before it, then it is: the blocks stay cut, and
#     the panel says why it has no plane.
#   - The answer changes nothing (the arrow let go where the round cuts):
#     the round is drawn once the answer came, then the panel's numbers.
#   - The answer moves the plane (the arrow moved on just before it was let
#     go): the round of the passed plane is never drawn, and the view ends
#     at the plane let go at, then its numbers.
#   - Escape while a round is held for the answer: the blocks whole again,
#     nothing of the drag shown after it.
# One layout: the view's rounds and the panel's answers are the same code in
# both (ui-section-drag-follow drags in Floating and Docked).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-section-drag-release-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-section-drag-release.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
ENDED="Panel Section Analysis: the section's drag ended"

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

# since: the log since the mark. line_of "text": the number of its first
# line with the text, empty without one.
since() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }
line_of() { since | grep -nF -- "$1" | head -1 | cut -d: -f1; }

# in_order "what" "text" "text"...: each text is in the log since the mark,
# first there in this order.
in_order() {
  local what=$1 before=0 at text
  shift
  for text in "$@"; do
    at=$(line_of "$text")
    [ -n "$at" ] || ui_fail "$what: '$text' not in the log"
    [ "$at" -gt "$before" ] || ui_fail "$what: '$text' came too early"
    before=$at
  done
  echo "ok   $what"
}

# hold_until_round "what" dx: presses the Distance arrow and moves it by 8
# steps of dx pixels, still held, until the round of the plane it came to
# runs. Sets PASSED (that plane) and AT (the pointer, "x y").
hold_until_round() {
  local fx fy i
  ui_wait_idle
  ui_mark
  read -r fx fy <<< "$(ui_logged_at "Manipulator Section Analysis offset")"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + $2 * i)) "$fy"
    sleep 0.05
  done
  AT="$((fx + $2 * 8)) $fy"
  ui_expect_new "Computing section view started" "$1: a round runs while the arrow is held"
  PASSED=$(since | sed -n 's/^Section analysis at \({"plane":.*}\)$/\1/p' | tail -1)
  [ -n "$PASSED" ] || ui_fail "$1: the drag did not move the plane"
}

# held_round "what": the round that ran at the release landed before the
# panel's answer and waits for it (that it was not drawn before: in_order).
held_round() {
  ui_expect_new "Section round view at $PASSED waits for the panel's answer: the drag ended" \
    "$1: the round landed between the release and the answer"
}

echo "=== Section Analysis: a round lands between the release and the panel's answer"
"$CLI" run "$WORK/model.json" --save "$WORK/blocks.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
MITCAD_TEST_SECTION_DELAY_MS=1500 MITCAD_TEST_SECTION_ANSWER_DELAY_MS=2500 \
  MITCAD_TEST_SECTION_ANSWER_FAILS=1 ui_start_app --chrome=floating --open "$WORK/blocks.mitcad"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Bodies shown: " "the blocks shown"
ui_mark
ui_step "section analysis (search)"      ui_command "Section Analysis"
ui_pick_origin_row YZ
ui_expect_new "Section Analysis Faces/Plane: 1 plane [plane yz]" "YZ picked"
ui_step "15 along X"                     ui_type_in "Panel Section Analysis input offset" "15"
ui_expect_new "Inspect Section Analysis: area 600, length 180" "the blocks cut at x = 15" 10
ui_wait_idle
ui_expect_log "Manipulator Section Analysis offset at" "the plane has its arrow"

echo "--- the answer fails"
hold_until_round "the answer fails" 2
xdotool mouseup 1
held_round "the answer fails"
ui_expect_new "Inspect Section Analysis: failed: The plane cannot be found." "the answer fails: the panel says why"
in_order "the answer fails: the blocks cut at the plane the section had, once the answer came" \
  "$ENDED" \
  "Section round view at $PASSED waits for the panel's answer: the drag ended" \
  "Panel Section Analysis: no plane where the drag ended; the section stays" \
  "Section view ready at $PASSED" \
  "Section round view drawn at $PASSED" \
  "Inspect Section Analysis: failed: The plane cannot be found."
since | grep -qF "Section analysis off" && ui_fail "the answer fails: the section went"
since | grep -qF "Section caps: none" && ui_fail "the answer fails: the blocks were shown whole"

echo "--- the answer changes nothing"
hold_until_round "the same plane" 2
xdotool mouseup 1
held_round "the same plane"
ui_expect_new "Inspect Section Analysis: area 600, length 180" "the same plane: the panel's numbers" 10
in_order "the same plane: drawn once the answer came, then the numbers" \
  "$ENDED" \
  "Section round view at $PASSED waits for the panel's answer: the drag ended" \
  "Section view ready at $PASSED" \
  "Section round view drawn at $PASSED" \
  "Inspect Section Analysis: area 600, length 180"

echo "--- the answer moves the plane"
hold_until_round "another plane" -2
read -r x y <<< "$AT"
xdotool mousemove $((x - 40)) "$y" mouseup 1
held_round "another plane"
ui_expect_new "Section round view at $PASSED not drawn: the drag ended at a newer plane" \
  "another plane: the passed plane's round dropped"
ui_expect_new "Inspect Section Analysis: area 600, length 180" "another plane: the panel's numbers" 10
LAST=$(since | sed -n 's/^Section analysis at \({"plane":.*}\)$/\1/p' | tail -1)
[ "$LAST" != "$PASSED" ] || ui_fail "another plane: the release did not move the plane on"
in_order "another plane: the view ends at the plane let go at, then the numbers" \
  "$ENDED" \
  "Section round view at $PASSED waits for the panel's answer: the drag ended" \
  "Section round view at $PASSED not drawn: the drag ended at a newer plane" \
  "Section analysis at $LAST" \
  "Section view ready at $LAST" \
  "Section round view drawn at $LAST" \
  "Inspect Section Analysis: area 600, length 180"
since | grep -qF -e "Section view ready at $PASSED" -e "Section round view drawn at $PASSED" &&
  ui_fail "another plane: a plane the drag had passed was drawn after the drag ended"

echo "--- Escape while a round is held"
hold_until_round "Escape" 2
xdotool mouseup 1
held_round "Escape"
ui_key Escape
ui_expect_new "Command Section Analysis cancelled" "Escape: the panel cancelled"
ui_expect_new "Section caps: none" "Escape: the blocks whole again"
ui_wait_idle
ui_sync
ui_crashed && ui_fail "crashed after Escape"
since | tail -n +"$(line_of "Command Section Analysis cancelled")" | grep -q "^Section view ready at " &&
  ui_fail "Escape: a round of the drag was shown after it"
echo "ok   Escape: nothing of the drag shown after it"
ui_stop_app
ui_finish "UI Section Analysis: a round between the release and the panel's answer"
