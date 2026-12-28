#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/features/combine.rs app/commands/MoveCommands.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowNative.cpp
# A Combine that succeeds but leaves the solid geometry unchanged says so
# (mitcad#2810, GitHub mitcad/Mitcad#665), through the real UI: two blocks
# 20 mm apart.
#   - Join: the panel says, as information, that the bodies do not touch
#     and stay separate bodies; OK keeps the join (the first block as it
#     was, the second a body of the Combine, mitcad#2986) and says it again
#     in the message area, as information, in place of "Done.".
#   - Edited to a cut with Keep Tools on: the tool removes no material, the
#     target is unchanged, said in the panel and on OK; the tool stays.
#   - Edited again with Keep Tools off: the same, and that the tool bodies
#     are removed all the same.
#   - Neither the recompute after an undo nor a redo says it again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-combine-unchanged-test.sh [screenshot.png]
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-combine-unchanged.XXXXXX)
FILE=$WORK/apart.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

JOINED="The bodies do not touch, so the join changes no geometry: they stay separate bodies."
CUT_KEPT="The tools remove no material, so the target body is unchanged."
CUT_GONE="The tools remove no material, so the target body is unchanged; the tool bodies are removed as Keep Tools is off."

# Sketch1 (F1) 20 x 20 at the origin, Extrude1 (F2) 10 up: F2.b0.
# Sketch2 (F3) 20 x 20 at x = 40, Extrude2 (F4) 10 up: F4.b0, 20 mm away.
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Bodies shown: " "the blocks shown"
ui_expect_log "Body F4.b0 at " "the second block shown"

echo "--- Join of the two blocks apart"
ui_mark
ui_step "combine (search)"               ui_command "Combine"
ui_step "pick the first block"           ui_click_logged "Body F2.b0"
ui_expect_new "Combine Target Body: 1 body [body F2.b0]" "the target picked"
# Where the pick logged it clear of the cards over the view: the body's
# centre can lie under the Command card (mitcad#5991).
ui_sync
ui_step "pick the second block"          ui_click_pick "body F4.b0/"
ui_expect_new "Combine Tool Bodies: 1 body [body F4.b0]" "the tool picked"
ui_expect_new "Preview Combine: ok, remark: $JOINED" "the preview says the solids stay separate"
ui_expect_new "Panel Combine message: information: $JOINED" "the panel says it as information"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
# 4000 mm3 each: the second block a body of the Combine (F5), the first
# block's body as it was.
ui_expect_volume "New body [A-Za-z0-9]* (F5.b0): volume \([0-9.]*\) mm3" 4000 "the second block a body of its own"
grep -qF "(F2.b0): volume 4000.000 ->" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "the first block's volume changed"
ui_expect_new "Feature remark: $JOINED" "said when applied"
ui_expect_new "Status info: $JOINED" "in the message area, as information"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- Undo and redo say nothing of it"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_sync
# (Not a pipeline into grep -q under pipefail: ui_expect_new.)
grep -qF "Feature remark: " < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "an undo or a redo repeated the remark"
echo "ok   undo and redo repeat nothing"

echo "--- Edited to a cut with Keep Tools on"
ui_mark
ui_step "double-click Combine1"          ui_double_click_logged "Timeline Combine1"
ui_expect_new "Editing F5 with Combine" "editing the combine"
ui_step "Cut"                            ui_choose "Panel Combine input operation" 1
ui_step "Keep Tools on"                  ui_click_logged "Panel Combine input keep_tools"
ui_expect_new "Preview Combine: ok, remark: $CUT_KEPT" "the preview says the target is unchanged"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Edited F5" "edited"
ui_expect_new "Feature remark: $CUT_KEPT" "said when applied"
ui_expect_new "Status info: $CUT_KEPT" "in the message area"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- Edited again with Keep Tools off"
ui_mark
ui_step "double-click Combine1"          ui_double_click_logged "Timeline Combine1"
ui_expect_new "Editing F5 with Combine" "editing the combine again"
ui_step "Keep Tools off"                 ui_click_logged "Panel Combine input keep_tools"
ui_expect_new "Preview Combine: ok, remark: $CUT_GONE" "the preview says the tools still go"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Edited F5" "edited"
ui_expect_new "Feature remark: $CUT_GONE" "said when applied"
ui_expect_new "Status info: $CUT_GONE" "in the message area"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI combine unchanged test"
