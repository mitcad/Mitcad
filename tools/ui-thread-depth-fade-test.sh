#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/hole.rs
# check-all sources: core/model/src/features/thread.rs geometry/src/thread.cpp tools/cli
# A tapped hole's thread depth of its own and a modelled thread's fade
# (mitcad#3136), through the real UI on designs mitcad-cli makes: a
# 60 x 40 x 20 block (Sketch1 F1, Extrude1 F2) with an M6x1 tapped hole
# drilled 15 deep under a 90-degree countersink (Hole1 F3), and a rod 6
# across and 30 long with a modelled M6x1 thread 15 long from its top end
# (Thread1 F3):
#   1. The hole's thread stored 8 long from 1 below the wall's start (a
#      partial span, as an import writes it): Hole1 opens for editing with
#      Thread Depth and Thread Offset shown; the drill's Depth typed 16 and
#      OK; saved, the thread keeps its 8 and its 1 and the drill is 16 deep.
#   2. The hole threaded over its whole wall: Hole1 edited, Full Wall off,
#      Thread Depth 10, Modeled and Fade Out on: OK and saved, the drill
#      still 15 deep, the thread 10 long, modelled, with a fade of 2.5
#      pitches. Edited again, Fade Size Custom and Fade Length 3 (the wall
#      goes on about 3.96 past the thread, below the countersink's cone):
#      saved with the fade's length.
#   3. Thread1 edited, Fade Out on: OK and saved with a fade at its end
#      inside the face.
# Every saved design builds again when mitcad-cli opens it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-depth-fade-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-thread-depth-fade.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# block_with thread: the block and Hole1, its thread with `thread`'s
# fields (a JSON object's inside).
block_with() {
  cat << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "hole", "diameter": 6,
    "kind": {"type": "countersink", "diameter": 7, "angle": "90 deg"},
    "extent": {"type": "distance", "depth": 15},
    "placement": {"type": "plane", "plane": {"origin": [0, 0, 20], "normal": [0, 0, 1]},
      "points": [[30, 20, 20]]},
    "thread": {"designation": "M6x1", "class": "6H"$1}}}
]
EOF
}
block_with ', "length": 8, "offset": 1' > "$WORK/span.json"
block_with '' > "$WORK/wall.json"
cat > "$WORK/rod.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 6},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
    "thread": {"designation": "M6x1", "class": "6g"}, "modeled": true, "length": 15}}
]
EOF
for name in span wall rod; do
  "$CLI" run "$WORK/$name.json" --save "$WORK/$name.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli $name"; }
done

# check description file expectations...: the expectations (JSON objects)
# hold for the saved design.
check() {
  local description=$1 file=$2
  shift 2
  local IFS=,
  printf '[%s]\n' "$*" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$file" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$description"; }
  echo "ok   $description"
}

# owned uid value: a parameter of the feature with this value (mm).
owned() {
  printf '{"expect": {"query": {"query": "parameters"}, "some": {"owner": "%s", "value": %s}}}' "$1" "$2"
}

# edit file row command: the design opened, the timeline row double-clicked.
edit() {
  ui_start_app --open "$1"
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Bodies shown: F2.b0" "the design shown"
  ui_mark
  ui_step "double-click $2"                ui_double_click_logged "Timeline $2"
  ui_expect_new "Editing F3 with $3" "$2 opens for editing" 30
}

# ok_and_save file command: OK, the edit made, the design saved.
ok_and_save() {
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Edited F3" "edited" 120
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_mark
  ui_step "save (Ctrl+S)"                  ui_key ctrl+s
  ui_expect_new "Saved $1" "saved"
  ui_stop_app
}

# shown command id label: the panel's input is listed and not hidden.
shown() {
  local place
  place=$(grep "Panel $1 input $2 at" "$UI_LOG" | tail -1)
  [ -n "$place" ] || ui_fail "$3 is not listed"
  [[ $place == *"(hidden)" ]] && ui_fail "$3 is hidden"
  echo "ok   $3 shown"
}

ui_start_display

echo "=== 1. A stored partial span kept through an edit of the drill"
edit "$WORK/span.mitcad" Hole1 Hole
shown Hole thread_length "Thread Depth"
shown Hole thread_offset "Thread Offset"
ui_step "depth 16"                         ui_type_in "Panel Hole input depth" "16"
ui_expect_new "Preview Hole: ok" "previewed" 60
ok_and_save "$WORK/span.mitcad"
check "the thread kept its length 8 and offset 1, the drill 16 deep" "$WORK/span.mitcad" \
  '{"expect": {"feature": "F3", "status": "ok"}}' \
  "$(owned F3 8)" "$(owned F3 1)" "$(owned F3 16)"

echo "=== 2. A modelled thread 10 deep in the 15 deep drill, fading out"
edit "$WORK/wall.mitcad" Hole1 Hole
ui_mark
ui_step "Full Wall off"                    ui_click_logged "Panel Hole input thread_full_wall"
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
ok_and_save "$WORK/wall.mitcad"
check "the drill 15 deep, the thread 10 long, modelled, fading out" "$WORK/wall.mitcad" \
  '{"expect": {"feature": "F3", "status": "ok"}}' \
  '{"expect": {"query": {"query": "feature", "uid": "F3"}, "result": {"def": {"thread": {"modeled": true, "fade": {}}}}}}' \
  "$(owned F3 10)" "$(owned F3 15)"

echo "--- The fade's length of its own"
edit "$WORK/wall.mitcad" Hole1 Hole
shown Hole fade_size "Fade Size"
ui_mark
ui_step "Fade Size: Custom"                ui_choose "Panel Hole input fade_size" 1
ui_expect_new "Hole: Fade Size = Custom" "a length of its own"
ui_step "fade length 3"                    ui_type_in "Panel Hole input fade_length" "3"
ui_expect_new "Preview Hole: ok" "the longer fade previewed" 120
ok_and_save "$WORK/wall.mitcad"
check "the fade 3 long" "$WORK/wall.mitcad" \
  '{"expect": {"feature": "F3", "status": "ok"}}' "$(owned F3 3)" "$(owned F3 10)"

echo "=== 3. The rod's thread fading out at its end"
edit "$WORK/rod.mitcad" Thread1 Thread
ui_mark
ui_step "Fade Out"                         ui_click_logged "Panel Thread input fade"
ui_expect_new "Thread: Fade Out = on" "fading out"
ui_expect_new "Preview Thread: ok" "the fade previewed" 120
ok_and_save "$WORK/rod.mitcad"
check "the thread fading out at its end" "$WORK/rod.mitcad" \
  '{"expect": {"feature": "F3", "status": "ok"}}' \
  '{"expect": {"query": {"query": "feature", "uid": "F3"}, "result": {"def": {"modeled": true, "fade": {}}}}}'

ui_finish "UI thread depth and fade test"
