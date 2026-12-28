#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BoardResultLines.cpp app/commands/BendBoardCommands.cpp app/commands/ModifyCommands.cpp
# check-all sources: core/model/src/features/bend_board.rs core/model/src/features/bend_board core/model-api/src/bend_board.rs tools/cli
# Bend Board through the real UI, on a design mitcad-cli makes in inches: a
# board 400 x 100 x 18 mm (Box1, F1, Body1) with a V-fold's Kerf Cuts (KerfCuts1,
# F2, on the top at 200: a sharp 90° V-bit, one kerf, as tools/cli/tests/bend_board.json).
# Bend Board, the board picked as Board: the row lists KerfCuts1, checked, at
# Amount 100; Amount 50: the result line in inches (bent 45° of 90°, one hinge
# at 45°, the kerf 0.738 in open), OK, the design saved: BendBoard1 bends
# KerfCuts1 by 50 and the bend_board query says it turned 45°; BendBoard1
# edited again: Amount 50 loaded and its result line, the board picked again
# keeps its Kerf Cuts; a second Bend Board on the same board lists nothing
# left to bend. A second V-fold, KerfCuts2 (F3), is on the bottom face at 320 (cut
# after the top's, whose kerf it measures the board past): its line says the
# other way and the query has other_way. The design again without its Bend
# Board, the timeline marker between the two Kerf Cuts: the row lists
# KerfCuts1 alone, and the Bend Board is added between them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-bend-board-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

# The space between a size and its unit in the result lines.
NBSP=$'\xc2\xa0'

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-bend-board.XXXXXX)
FILE=$WORK/model.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/model.json" << 'EOS'
[
  {"cmd": "set_units", "length": "in"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 400, "width": 100, "height": 18, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
    "from_face": "F1:side3", "measure_to": "middle", "distance": 200, "radius": 18,
    "angle": "90 deg", "tool": "tapered_flat", "diameter": 40, "included_angle": "90 deg",
    "min_thickness": 2}},
  {"cmd": "add_feature", "def": {"type": "kerf_cuts", "body": "F1.b0", "face": "F1:bottom",
    "from_face": "F1:side3", "measure_to": "middle", "distance": 320, "radius": 18,
    "angle": "90 deg", "tool": "tapered_flat", "diameter": 40, "included_angle": "90 deg",
    "min_thickness": 2}}
]
EOS
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli model"; }

# The same design, its marker after KerfCuts1.
ROLLED=$WORK/rolled.mitcad
python3 -c 'import json, sys
steps = json.load(open(sys.argv[1]))
json.dump(steps + [{"cmd": "set_marker", "position": 2}], open(sys.argv[2], "w"))' "$WORK/model.json" "$WORK/rolled.json"
"$CLI" run "$WORK/rolled.json" --save "$ROLLED" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli model with its marker rolled back"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0" "the board shown"

echo "--- Bend Board on the board"
ui_mark
ui_step "Bend Board"                       ui_command "Bend Board"
ui_expect_new "Command Bend Board started" "the panel opened" 30
ui_mark
ui_step "Board"                            ui_click_logged "Panel Bend Board input board"
ui_expect_new "Pick places:" "the picks are logged"
ui_step "click the board"                  ui_click_pick "body F1.b0/ at"
ui_expect_new "Panel Bend Board label bends.0.use: KerfCuts1" "the row lists KerfCuts1" 30
ui_expect_log "Panel Bend Board label bends.1.use: KerfCuts2" "and KerfCuts2"
ui_expect_new "Preview Bend Board: ok" "the board previewed bent 100 %" 30
ui_expect_log "Panel Bend Board note result: KerfCuts1: bent 90° · kerfs" "bent 90° at 100 %"
# KerfCuts2 is on the bottom face: its hinges turn the other way.
ui_expect_log "KerfCuts2: bent 90° the other way · kerfs" "KerfCuts2 the other way"
ui_mark
ui_step "Amount 50"                        ui_type_in "Panel Bend Board input bends.0.amount" "50"
# The count is a %n text: "1 hinge" with the English plurals.
ui_expect_new "Panel Bend Board note result: KerfCuts1: bent 45° of 90° · 1 hinge" "the result line" 30
ui_expect_log "at 45° · kerfs 0.738${NBSP}in open" "the result line in inches"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added bend board, 2 bend(s)" "the Bend Board added" 30
ui_expect_log "Timeline BendBoard1 at" "BendBoard1 in the timeline"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"

cat > "$WORK/check.json" << 'EOS'
[
  {"expect": {"feature": "F4", "status": "ok"}},
  {"expect": {"query": {"query": "bend_board", "uid": "F4"},
    "result": {"name": "BendBoard1", "fixed": "from_end",
               "bends": [{"kerf_cuts": "F2", "turned_deg": 45, "target_deg": 90},
                         {"kerf_cuts": "F3", "turned_deg": 90, "other_way": true}]}}}
]
EOS
"$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
  { cat "$WORK/check.log"; ui_fail "the saved Bend Board is not 45°"; }
echo "ok   BendBoard1 turned 45° of 90°"

echo "--- BendBoard1 edited: Amount 50 loaded"
ui_double_click_expect "Timeline BendBoard1" "Editing F4 with Bend Board" "editing BendBoard1"
ui_expect_new "Panel Bend Board label bends.0.use: KerfCuts1" "the row lists KerfCuts1" 30
ui_expect_new "Preview Bend Board: ok" "the loaded bend previewed" 30
ui_expect_log "Panel Bend Board note result: KerfCuts1: bent 45° of 90° · 1 hinge" "the loaded result line"
echo "--- The board picked again: its own Kerf Cuts stay listed"
ui_mark
ui_step "click the board (takes it off)"   ui_click_pick "body F1.b0/ at"
ui_step "click the board (picks it again)" ui_click_pick "body F1.b0/ at"
ui_expect_new "Panel Bend Board label bends.0.use: KerfCuts1" "KerfCuts1 is listed again" 30
# The note is unchanged (its Amount 50 kept): the bend is previewed again.
ui_expect_new "Preview Bend Board: ok" "KerfCuts1 still bent, previewed again" 30
ui_step "Cancel (Esc)"                     ui_key Escape
ui_wait_idle

echo "--- A second Bend Board: nothing left to bend"
ui_mark
ui_step "Bend Board"                       ui_command "Bend Board"
ui_expect_new "Command Bend Board started" "the panel opened again" 30
ui_mark
ui_step "Board"                            ui_click_logged "Panel Bend Board input board"
ui_expect_new "Pick places:" "the picks are logged"
ui_step "click the board"                  ui_click_pick "body F1.b0/ at"
ui_expect_new "Bend Board Board: 1 body" "the board picked" 30
ui_wait_idle
if grep -q "Panel Bend Board label bends.0.use" <(tail -n +"$UI_MARK" "$UI_LOG"); then
  ui_fail "the bent Kerf Cuts is listed again"
fi
echo "ok   no Kerf Cuts left to list"
ui_step "Cancel (Esc)"                     ui_key Escape
ui_wait_idle
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "--- The marker before KerfCuts2: only KerfCuts1 can be bent there"
ui_start_app --open "$ROLLED"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0" "the board shown"
ui_mark
ui_step "Bend Board"                       ui_command "Bend Board"
ui_expect_new "Command Bend Board started" "the panel opened" 30
ui_mark
ui_step "Board"                            ui_click_logged "Panel Bend Board input board"
ui_expect_new "Pick places:" "the picks are logged"
ui_step "click the board"                  ui_click_pick "body F1.b0/ at"
ui_expect_new "Panel Bend Board label bends.0.use: KerfCuts1" "the row lists KerfCuts1" 30
ui_wait_idle
if grep -q "Panel Bend Board label bends.1.use" <(tail -n +"$UI_MARK" "$UI_LOG"); then
  ui_fail "KerfCuts2 is listed, which comes after the marker"
fi
echo "ok   and not KerfCuts2, which comes after the marker"
ui_expect_new "Preview Bend Board: ok" "the board previewed bent" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added bend board, 1 bend(s)" "the Bend Board added at the marker" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI bend board test"
