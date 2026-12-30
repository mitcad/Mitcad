#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp core/model/src/features/sheet.rs
# check-all sources: core/model/src/sheet/folded/join.rs tools/cli
# The Face panel's Join with a target sheet (mitcad#3128, GitHub #985)
# through the real UI. Design (mitcad-cli): rules t = 2, r = 3, K = 0.3, the
# reference side the front;
#   - a 40 x 20 Face on XY (F3.b0, z = 0..2, volume 1600);
#   - Sketch3 (F4): a 30 x 10 rectangle at y = 40..50, apart;
#   - a 10 mm block at x = 100 (F5.b0);
#   - Sketch4 (F6): two 10 x 8 tabs beside the panel's edge y = 20.
#   1. Face: the newest profile (a tab) and the other tab picked; Join; the
#      Target Sheet input picks the panel's top face, which does not go
#      into Profiles; OK: one feature, F3.b0 1600 -> 1920.
#   2. The joined face edited from the timeline: Join and its target come
#      back, the edit previews and OK keeps 1920.
#   3. Join with the block as the target: the panel says to select a sheet.
#   4. An ordinary Face (New Body, the default) of Sketch3's rectangle: a
#      new sheet of 600.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-face-join-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sheet-face-join.XXXXXX") || exit 2
FILE=$WORK/join.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
TAB1=$RECT
TAB2='r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}'
TOP='F3.b0/F3:sheet_back(0)'
cat > "$WORK/model.json" << EOF
[
  {"cmd":"add_feature","def":{"type":"sheet_rules","thickness":2,"bend_radius":3,"allowance":{"type":"k_factor","k":0.3},"reference_side":"front","bend_relief":{"type":"rectangular","width":2,"depth":3},"corner_relief":{"type":"round","width":2,"depth":3}}},
  {"cmd":"sketch.create"},
  {"cmd":"sketch.add_rectangle","sketch":"F2","corner":[0,0],"width":40,"height":20},
  {"cmd":"add_feature","def":{"type":"sheet_face","rules":"F1","profiles":[{"sketch":"F2","region":"$RECT"}]}},
  {"expect":{"body":"F3.b0","volume":1600}},
  {"cmd":"sketch.create"},
  {"cmd":"sketch.add_rectangle","sketch":"F4","corner":[0,40],"width":30,"height":10},
  {"cmd":"add_feature","def":{"type":"box","plane":"xy","corner":[100,0],"length":10,"width":10,"height":10,"operation":"new_body"}},
  {"cmd":"sketch.create"},
  {"cmd":"sketch.add_rectangle","sketch":"F6","corner":[5,20],"width":10,"height":8},
  {"cmd":"sketch.add_rectangle","sketch":"F6","corner":[25,20],"width":10,"height":8}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# no_new "text" description: no such line since the mark.
no_new() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1" && ui_fail "$2"
  echo "ok   $2"
}

# panel_input_shown input: the last layout of the Face panel shows it.
panel_input_shown() {
  grep "Panel Face input $1 at" "$UI_LOG" | tail -1 | grep -qv "(hidden)"
}

# join_target "pick": Join chosen and the Target Sheet input given a face.
join_target() {
  ui_step "Operation: Join"                ui_choose "Panel Face input operation" 1
  ui_sync
  panel_input_shown target || ui_fail "no Target Sheet input with Join"
  ui_mark
  ui_step "the Target Sheet input"         ui_click_logged "Panel Face input target"
  ui_expect_new "Pick places:" "the target's faces can be picked"
  ui_mark
  ui_step "pick the target's face"         ui_click_pick "face $1"
  ui_expect_new "Face Target Sheet: 1 face [face ${1#*/} of ${1%%/*}" "the face picks the target"
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
grep -q "Failed features: [^n]" "$UI_LOG" && ui_fail "a feature failed"

echo "--- 1. Two tabs joined to the panel"
ui_mark
ui_step "face (search)"                    ui_command "Face"
ui_expect_new "Command Face started" "Face started"
ui_expect_new "Face Profiles: 1 profile [profile " "the newest profile taken"
ui_expect_new "Pick profile F6/" "the tabs can be picked"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Face Profiles: 1 profile [profile $TAB1 of F6]"; then
  OTHER=$TAB2
else
  OTHER=$TAB1
fi
ui_mark
ui_step "pick the other tab"               ui_click_pick "profile F6/$OTHER"
ui_expect_new "Face Profiles: 2 profiles" "both tabs taken"
panel_input_shown target && ui_fail "Target Sheet shown with New Body"
join_target "$TOP"
no_new "Face Profiles: 3 " "the target's face is not a profile"
no_new "Face Profiles: 1 " "the tabs stay the profiles"
ui_expect_new "Preview Face: ok" "the joined face previewed"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added sheet face of 2 profile(s), joined to a sheet" "one joined feature"
ui_expect_volume "Body [A-Za-z0-9]* (F3.b0): volume [0-9.]* -> \([0-9.]*\) mm3" 1920 "the panel with both tabs"

echo "--- 2. The joined face edited"
ui_double_click_expect "Timeline SheetFace2" "Editing F7 with Face" "editing the joined face"
ui_expect_new "Panel Face input target at" "the panel is laid out"
ui_sync
panel_input_shown target || ui_fail "the edit did not come back as Join with its target"
panel_input_shown rules && ui_fail "Rules shown for a joined face"
ui_expect_new "Preview Face: ok" "the edit previewed with its target"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F7" "edited"
grep -q "Recompute failed" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "the edited joined face failed"
echo "ok   the joined face still evaluates"

echo "--- 3. A block as the target"
ui_mark
ui_step "face (search)"                    ui_command "Face"
ui_expect_new "Command Face started" "Face started again"
ui_expect_new "Face Profiles: 1 profile [profile $RECT of F4]" "Sketch3's rectangle is the newest unused profile"
join_target "F5.b0/F5:top"
ui_expect_new "Panel Face error: A face joins a sheet-metal body: select a sheet as the target." \
  "the panel says to select a sheet"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Face cancelled" "cancelled"

echo "--- 4. An ordinary Face"
ui_mark
ui_step "face (search)"                    ui_command "Face"
ui_expect_new "Face Profiles: 1 profile [profile $RECT of F4]" "Sketch3's rectangle"
panel_input_shown target && ui_fail "Target Sheet shown: New Body is not the default"
ui_expect_new "Preview Face: ok" "previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_volume "New body [A-Za-z0-9]* (F8.b0): volume \([0-9.]*\) mm3" 600 "a new sheet of its own"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI sheet face join test"
