#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/hole.rs
# check-all sources: core/model/src/features/thread.rs geometry/src/thread.cpp tools/cli
# A tapped hole's thread depth of its own and a modelled thread's fade
# (mitcad#3136), through the real UI on one design mitcad-cli makes: two
# 60 x 40 x 20 blocks side by side, each with an M6x1 tapped hole drilled 15
# deep under a 90-degree countersink (Hole1 F3 in F2.b0, Hole2 F6 in F5.b0),
# and a rod 6 across and 30 long with a modelled M6x1 thread 15 long from
# its top end (Thread1 F9):
#   1. Hole1's thread stored 8 long from 1 below the wall's start (a
#      partial span, as an import writes it): it opens for editing with
#      Thread Depth and Thread Offset shown; the drill's Depth typed 16 and
#      OK; saved, the thread keeps its 8 and its 1 and the drill is 16 deep.
#   2. Hole2, threaded over its whole wall: edited, Full Wall off,
#      Thread Depth 10, Modeled and Fade Out on: OK and saved, the drill
#      still 15 deep, the thread 10 long, modelled, with a fade of 2.5
#      pitches. Edited again, Fade Size Custom and Fade Length 3 (the wall
#      goes on about 3.96 past the thread, below the countersink's cone):
#      saved with the fade's length.
#   3. Thread1 edited, Fade Out on: OK and saved with a fade at its end
#      inside the face.
# The design builds again after each save when mitcad-cli opens it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-depth-fade-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-thread-depth-fade.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# block x sketch extrude thread: a block at x and its hole, `sketch` and
# `extrude` their features' uids, the thread with `thread`'s fields (a JSON
# object's inside).
block() {
  cat << EOF
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "$2", "corner": [$1, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "$2", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "hole", "diameter": 6,
    "kind": {"type": "countersink", "diameter": 7, "angle": "90 deg"},
    "extent": {"type": "distance", "depth": 15},
    "placement": {"type": "plane", "plane": {"origin": [0, 0, 20], "normal": [0, 0, 1]},
      "points": [[$(($1 + 30)), 20, 20]]},
    "thread": {"designation": "M6x1", "class": "6H"$4}}},
EOF
}
FILE=$WORK/threads.mitcad
{
  echo "["
  block 0 F1 F2 ', "length": 8, "offset": 1'
  block 80 F4 F5 ''
  cat << EOF
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F7", "center": [-20, 20], "diameter": 6},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F7", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F8.b0", "face": "F8:side(c1)"}],
    "thread": {"designation": "M6x1", "class": "6g"}, "modeled": true, "length": 15}}
]
EOF
} > "$WORK/threads.json"
"$CLI" run "$WORK/threads.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# check description expectations...: the expectations (JSON objects) hold
# for a copy of the saved design (the application has the design open).
check() {
  local description=$1
  shift
  local IFS=,
  printf '[%s]\n' "$*" > "$WORK/check.json"
  cp "$FILE" "$WORK/saved.mitcad"
  "$CLI" run "$WORK/check.json" --open "$WORK/saved.mitcad" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$description"; }
  echo "ok   $description"
}

# owned uid value: a parameter of the feature with this value (mm).
owned() {
  printf '{"expect": {"query": {"query": "parameters"}, "some": {"owner": "%s", "value": %s}}}' "$1" "$2"
}

# edit row uid command: the timeline row double-clicked.
edit() {
  ui_mark
  ui_step "double-click $1"                ui_double_click_logged "Timeline $1"
  ui_expect_new "Editing $2 with $3" "$1 opens for editing" 30
}

# ok_and_save uid: OK, the edit made, the design saved.
ok_and_save() {
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited $1" "edited" 120
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_mark
  ui_step "save (Ctrl+S)"                  ui_key ctrl+s
  ui_expect_new "Saved $FILE" "saved"
}

# shown command id label: the panel's input is listed since the mark (the
# panel opened there, not one before it) and not hidden.
shown() {
  local place
  ui_expect_new "Panel $1 input $2 at" "$3 listed"
  ui_sync
  place=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "Panel $1 input $2 at" | tail -1)
  [[ $place == *"(hidden)" ]] && ui_fail "$3 is hidden"
  echo "ok   $3 shown"
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F2.b0, F5.b0, F8.b0" "the design shown"

echo "=== 1. A stored partial span kept through an edit of the drill"
edit Hole1 F3 Hole
shown Hole thread_length "Thread Depth"
shown Hole thread_offset "Thread Offset"
ui_step "depth 16"                         ui_type_in "Panel Hole input depth" "16"
ui_expect_new "Preview Hole: ok" "previewed" 60
ok_and_save F3
check "the thread kept its length 8 and offset 1, the drill 16 deep" \
  '{"expect": {"feature": "F3", "status": "ok"}}' \
  "$(owned F3 8)" "$(owned F3 1)" "$(owned F3 16)"

echo "=== 2. A modelled thread 10 deep in the 15 deep drill, fading out"
edit Hole2 F6 Hole
shown Hole thread_full_wall "Full Wall"
ui_mark
ui_step "Full Wall off"                   ui_click_logged "Panel Hole input thread_full_wall"
ui_expect_new "Hole: Full Wall = off" "a depth of its own"
ui_step "thread depth 10"                  ui_type_in "Panel Hole input thread_length" "10"
ui_mark
ui_step "Modeled"                          ui_click_logged "Panel Hole input modeled"
ui_expect_new "Hole: Modeled = on" "modelled"
ui_mark
ui_step "Fade Out"                         ui_click_logged "Panel Hole input fade"
ui_expect_new "Hole: Fade Out = on" "fading out"
ui_expect_new "Preview Hole: ok" "the modelled thread and its fade previewed" 120
grep -q "^Panel Hole error: " <(tail -n +"$UI_MARK" "$UI_LOG") &&
  ui_fail "a failure notice: $(grep "^Panel Hole error: " "$UI_LOG" | tail -1)"
ok_and_save F6
check "the drill 15 deep, the thread 10 long, modelled, fading out" \
  '{"expect": {"feature": "F6", "status": "ok"}}' \
  '{"expect": {"query": {"query": "feature", "uid": "F6"}, "result": {"def": {"thread": {"modeled": true, "fade": {}}}}}}' \
  "$(owned F6 10)" "$(owned F6 15)"

echo "--- The fade's length of its own"
edit Hole2 F6 Hole
shown Hole fade_size "Fade Size"
ui_mark
ui_step "Fade Size: Custom"                ui_choose "Panel Hole input fade_size" 1
ui_expect_new "Hole: Fade Size = Custom" "a length of its own"
ui_step "fade length 3"                    ui_type_in "Panel Hole input fade_length" "3"
ui_expect_new "Preview Hole: ok" "the longer fade previewed" 120
ok_and_save F6
check "the fade 3 long" \
  '{"expect": {"feature": "F6", "status": "ok"}}' "$(owned F6 3)" "$(owned F6 10)"

echo "=== 3. The rod's thread fading out at its end"
edit Thread1 F9 Thread
ui_mark
ui_step "Fade Out"                         ui_click_logged "Panel Thread input fade"
ui_expect_new "Thread: Fade Out = on" "fading out"
ui_expect_new "Preview Thread: ok" "the fade previewed" 120
ok_and_save F9
check "the thread fading out at its end" \
  '{"expect": {"feature": "F9", "status": "ok"}}' \
  '{"expect": {"query": {"query": "feature", "uid": "F9"}, "result": {"def": {"modeled": true, "fade": {}}}}}'

ui_finish "UI thread depth and fade test"
