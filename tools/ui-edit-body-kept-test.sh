#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/MainWindowVisibility.cpp app/framework/CommandSession.cpp
# A feature's edit shows the body it changes from the objects the view drew
# it with, not drawn anew (mitcad#5397): the edit rolls the body back (a
# new shape, drawn), and Esc gives the body at the end of the timeline
# back, the same shape as before the edit, which the view set aside when
# the roll-back replaced it and now shows again. The roll-back's refresh
# drew the edited feature's sketch, and the edit's start does not read and
# draw it again. A block and a second block joined into it (Extrude2);
# every body is set aside however quickly it was drawn
# (MITCAD_TEST_PARK_MIN_DRAW_MS=0).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edit-body-kept-test.sh
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-edit-body-kept.XXXXXX)
FILE=$WORK/joined.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_TEST_PARK_MIN_DRAW_MS=0
export MITCAD_LOG_TIMING=1 # the "Timing display" lines: bodies drawn anew or not

# Sketch1 (F1) 20 x 20 at the origin, Extrude1 (F2) 10 up: F2.b0.
# Sketch2 (F3) 20 x 20 at x = 10, Extrude2 (F4) 10 up, joined into F2.b0.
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
  {"expect": {"bodies": 1}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Bodies shown: F2.b0" "the joined block shown"
ui_wait_idle
ui_sync

echo "--- Extrude2 edited: the body rolled back, the body at the end set aside"
ui_double_click_expect "Timeline Extrude2" "Editing F4 with Extrude" "Extrude2 edited"
ui_expect_new "View bodies set aside: F2.b0" "the body at the end set aside by the roll-back"
ui_expect_new "Panel Extrude input distance at" "the panel shown"
ui_wait_idle
ui_sync
# The roll-back's refresh drew the sketches the edit shows; its start drew
# them once, not again.
ui_expect_new "Sketches for the edit of Extrude2 drawn by its roll-back" "the sketch not drawn again at the start"
# The unchanged preview gets the model's cached result, the same shape as
# the body at the end: the preview shows it from what was set aside, and
# Esc then keeps it as it is shown.
PREVIEW_RESTORED=0
if grep -q "View bodies shown again as set aside: F2.b0" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
  PREVIEW_RESTORED=1
  echo "ok   the preview showed the body at the end from what was set aside"
fi

echo "--- Esc: the body at the end shown again, not drawn anew"
ui_mark
ui_key Escape
ui_expect_new "Command Extrude cancelled" "the edit left"
if [ "$PREVIEW_RESTORED" = 0 ]; then
  ui_expect_new "View bodies shown again as set aside: F2.b0" "the body at the end shown from what was set aside"
fi
ui_wait_idle
ui_sync
# No body drawn anew from its faces after Esc: each change of the bodies
# showed one set aside ("Timing display: ..., 1 bodies, 0 new, ...").
DRAWN=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Timing display: .*, [1-9][0-9]* new' || true)
[ -z "$DRAWN" ] || ui_fail "a body was drawn anew after Esc: $DRAWN"
echo "ok   no body drawn anew after Esc"
ui_expect_log "Body F2.b0 at " "the body shown"
ui_crashed && ui_fail "crashed"
ui_finish "a feature's edit shows the body at the end again from what the view set aside"
