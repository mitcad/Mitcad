#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/MainWindowVisibility.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/framework/DisplayMeshes.cpp app/MainWindowJobs.cpp app/view/ViewEdges.cpp app/commands/ExtrudeCommands.cpp app/framework/PreviewBodies.cpp
# A feature's edit draws its first preview's body once (mitcad#5492): the
# edit's first preview meshes its bodies in the final tier at once, so the
# view draws them once and no refinement follows (through the interactive
# tier's stand-ins it drew them twice, the stand-ins and then the refined
# bodies). A block with a second block joined into it (Extrude2) and a
# third joined after that (Extrude3); Extrude2 is edited, so that its
# preview's body is one the view has not drawn. Esc then shows the body at
# the end of the timeline again from what the view set aside, though the
# preview's body was drawn in between. Every body is set aside however
# quickly it was drawn (MITCAD_TEST_PARK_MIN_DRAW_MS=0). The edit's bodies
# drawn anew take the edge copies the model's jobs made (mitcad#5609).
# Then the last feature, Extrude3, is edited (mitcad#5397): the roll-back's
# refresh drew its sketch, and the edit's start does not read and draw it
# again; its unchanged preview is the body at the end itself, and after Esc
# no body is drawn anew.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edit-first-preview-test.sh
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-edit-first-preview.XXXXXX)
FILE=$WORK/joined.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_TEST_PARK_MIN_DRAW_MS=0
export MITCAD_LOG_TIMING=1 # the "Timing display" lines: bodies drawn anew or not

# Sketch1 (F1) 20 x 20 at the origin, Extrude1 (F2) 10 up: F2.b0.
# Sketch2 (F3) 20 x 20 at x = 10, Extrude2 (F4) 10 up, joined into F2.b0.
# Sketch3 (F5) 20 x 20 at y = 10, Extrude3 (F6) 10 up, joined into F2.b0.
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "join", "participants": ["F2.b0"]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [0, 10], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "join", "participants": ["F2.b0"]}},
  {"expect": {"bodies": 1}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Bodies shown: F2.b0" "the joined blocks shown"
ui_wait_idle
ui_sync

echo "--- Extrude2 edited: its first preview meshed in the final tier, drawn once"
ui_double_click_expect "Timeline Extrude2" "Editing F4 with Extrude" "Extrude2 edited"
EDIT_MARK=$UI_MARK
ui_expect_new "View bodies set aside: F2.b0" "the body at the end set aside by the roll-back"
ui_expect_new "Panel Extrude input distance at" "the panel shown"
ui_expect_new "Preview Extrude: ok" "the first preview shown"
ui_wait_idle
ui_sync
EDIT_LINES=$(tail -n +$((EDIT_MARK + 1)) "$UI_LOG")
# Its bodies meshed on the model's thread in the final tier: the line
# without "(interactive)".
MESHED=$(grep -E "^Display meshes of preview: [0-9]+ bodies in [0-9]+ ms on the model's thread$" <<< "$EDIT_LINES" || true)
[ -n "$MESHED" ] || ui_fail "the edit's first preview was not meshed in the final tier: $(grep -E '^Display meshes of preview' <<< "$EDIT_LINES" | head -3)"
echo "ok   $MESHED"
STAND_INS=$(grep -E '^Display meshes of preview: .*\(interactive\)$' <<< "$EDIT_LINES" || true)
[ -z "$STAND_INS" ] || ui_fail "the edit's first preview was meshed through stand-ins: $STAND_INS"
# A moment for a refinement that would follow (its timer, 250 ms).
sleep 1
ui_sync
REFINED=$(tail -n +$((EDIT_MARK + 1)) "$UI_LOG" | grep -E '^Preview Extrude: refining the display meshes' || true)
[ -z "$REFINED" ] || ui_fail "the edit's first preview was refined (its bodies drawn twice): $REFINED"
echo "ok   no refinement after the edit's first preview"
# What the bodies drawn anew took from those set aside (not checked: the
# kernel decides which edges a join keeps).
grep -E '^View body .* edge copies: ' <<< "$(tail -n +$((EDIT_MARK + 1)) "$UI_LOG")" | sed 's/^/note: /' || true
# The edit's bodies drawn anew (rolled back, the preview's) take the edge
# copies the model's jobs made after meshing them (mitcad#5609), none made
# on the window's thread.
FROM_JOBS=$(tail -n +$((EDIT_MARK + 1)) "$UI_LOG" |
  grep -cE "^View body F2\.b0 edge copies: [0-9]+ made by the model's job, none here$" || true)
[ "${FROM_JOBS:-0}" -ge 1 ] ||
  ui_fail "no body of the edit took the edge copies made by the model's jobs: $(tail -n +$((EDIT_MARK + 1)) "$UI_LOG" | grep -E '^(View body .* edge copies|Display edge copies of)' | head -5)"
echo "ok   $FROM_JOBS body draw(s) of the edit took the edge copies made by the model's jobs"
grep -E '^Display edge copies of ' <<< "$(tail -n +$((EDIT_MARK + 1)) "$UI_LOG")" | sed 's/^/note: /' || true

echo "--- Esc: the body at the end shown again, not drawn anew"
ui_mark
ui_key Escape
ui_expect_new "Command Extrude cancelled" "the edit left"
ui_expect_new "View bodies shown again as set aside: F2.b0" "the body at the end shown from what was set aside"
ui_wait_idle
ui_sync
DRAWN=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Timing display: .*, [1-9][0-9]* new' || true)
[ -z "$DRAWN" ] || ui_fail "a body was drawn anew after Esc: $DRAWN"
echo "ok   no body drawn anew after Esc"
ui_expect_log "Body F2.b0 at " "the body shown"

echo "--- Extrude3, the last feature, edited: its sketch not drawn again, the body at the end kept"
ui_double_click_expect "Timeline Extrude3" "Editing F6 with Extrude" "Extrude3 edited"
ui_expect_new "Panel Extrude input distance at" "the panel shown"
ui_expect_new "Preview Extrude: ok" "the unchanged preview shown"
ui_wait_idle
ui_sync
# The roll-back's refresh drew the sketches the edit shows; its start drew
# them once, not again.
ui_expect_new "Sketches for the edit of Extrude3 drawn by its roll-back" "the sketch not drawn again at the start"
ui_mark
ui_key Escape
ui_expect_new "Command Extrude cancelled" "the edit left"
ui_wait_idle
ui_sync
# The unchanged preview is the body at the end itself, shown by the preview
# or by Esc from what the view set aside: either way none is drawn anew.
DRAWN=$(grep -E '^Timing display: .*, [1-9][0-9]* new' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") || true)
[ -z "$DRAWN" ] || ui_fail "a body was drawn anew after the last feature's edit: $DRAWN"
echo "ok   no body drawn anew after Esc"
ui_crashed && ui_fail "crashed"
ui_finish "a feature's edit draws its first preview once and shows the body at the end again after Esc"
