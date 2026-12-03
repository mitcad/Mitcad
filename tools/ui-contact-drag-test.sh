#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/framework/DocumentSession.cpp
# check-all sources: core/model/src/contact.rs core/model/src/document/joints.rs geometry/src/motion_contact.cpp tools/cli
# Drags checked against contact sets stay responsive (mitcad#3048), through
# the real UI, on a design mitcad-cli makes: Plate:1 (a 40 x 40 x 10 block,
# grounded); Crank:1 (a 22 x 6 x 5 bar from x = -2 to 20 about its origin,
# turning on Joint1 about (20, 30) on the plate); Rack:1 (a 40 x 8 x 5 block,
# y from 0 to 8, sliding along x on Joint2), linked to the crank as a rack
# and pinion (radius 10); Wall:1 and Back:1 (grounded) 1 mm beyond the
# rack's ends; StopA:1 and StopB:1 (grounded 3 mm blocks) where the crank's
# box passes at 45 degrees while the crank itself stays clear of them. The
# contact set Gears holds the crank and the stops (their boxes meet, their
# solids never do), Ends the rack and the walls (suppressed at first).
#   1. Each check of a drag's preview made slow (MITCAD_TEST_RECOMPUTE_DELAY_MS
#      "drag preview"): the preview is a job, and the view answers the sync
#      key while it runs; the release keeps both linked joints' values, as
#      one undo step.
#   2. Ends edited not suppressed: a drag far round stops where the rack
#      touches a wall (1 mm along), and says so.
#   3. The release's check made slow ("drag_occurrence"): Esc in its
#      progress dialog cancels it, the dialog goes and nothing moved.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-contact-drag-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-contact-drag.XXXXXX)
FILE=$WORK/drag.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Plate (O1): F1, F2 (Body1); Crank (O2): F3, F4 (Body2); Rack (O3): F5, F6
# (Body3); Wall (O4): F7, F8 (Body4); Back (O5): F9, F10 (Body5); StopA
# (O6): F11, F12 (Body6); StopB (O7): F13, F14 (Body7); Joint1 F15, Joint2
# F16, MotionLink1 F17.
sed "s/RECT/$RECT/g" > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Plate"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Crank", "transform": {"translation": [20, 30, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-2, -3], "width": 22, "height": 6},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Rack", "transform": {"translation": [0, 0, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [0, 0], "width": 40, "height": 8},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Wall", "transform": {"translation": [41, 0, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F7", "corner": [0, 0], "width": 5, "height": 8},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F7", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Back", "transform": {"translation": [-6, 0, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F9", "corner": [0, 0], "width": 5, "height": 8},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F9", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "StopA", "transform": {"translation": [35, 45, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F11", "corner": [0, 0], "width": 3, "height": 3},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F11", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "StopB", "transform": {"translation": [35, 12, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F13", "corner": [0, 0], "width": 3, "height": 3},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F13", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Plate:1"},
  {"cmd": "ground_occurrence", "occurrence": "Wall:1"},
  {"cmd": "ground_occurrence", "occurrence": "Back:1"},
  {"cmd": "ground_occurrence", "occurrence": "StopA:1"},
  {"cmd": "ground_occurrence", "occurrence": "StopB:1"},
  {"cmd": "add_joint", "kind": "revolute", "flip": true,
    "a": {"occurrence": "Crank:1", "geometry": {"body": "F4.b0", "face": "F4:start(RECT)"},
          "frame_override": {"origin": [0, 0, 0]}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [20, 30, 10]}}},
  {"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true,
    "a": {"occurrence": "Rack:1", "geometry": {"body": "F6.b0", "face": "F6:start(RECT)"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [20, 4, 10]}}},
  {"cmd": "add_motion_link", "a": {"joint": "Joint1", "motion": "rz"}, "b": {"joint": "Joint2", "motion": "tx"},
    "coupling": {"type": "rack_pinion", "radius": 10}},
  {"cmd": "add_contact_set", "name": "Gears", "occurrences": ["Crank:1", "StopA:1", "StopB:1"]},
  {"cmd": "add_contact_set", "name": "Ends", "occurrences": ["Rack:1", "Wall:1", "Back:1"], "suppressed": true},
  {"expect": {"occurrence": "Crank:1", "body": "Body2", "center": [29, 30, 12.5], "tolerance": 1e-6}},
  {"expect": {"occurrence": "Rack:1", "body": "Body3", "center": [20, 4, 12.5], "tolerance": 1e-6}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

check() {
  printf '[%s]\n' "$2" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$1"; }
  echo "ok   $1"
}

AT_START='{"expect": {"occurrence": "Crank:1", "body": "Body2", "center": [29, 30, 12.5], "tolerance": 1e-6}},
   {"expect": {"occurrence": "Rack:1", "body": "Body3", "center": [20, 4, 12.5], "tolerance": 1e-6}}'

# unfold "Root/<folder>": opens a browser folder whose rows are out of sight.
unfold() {
  local last
  last=$(grep -F "Browser $1/" "$UI_LOG" | grep -v "^Browser arrow\|^Browser eye" | tail -1)
  if [ -z "$last" ] || [[ $last == *" out of sight" ]]; then
    ui_step "open $1"                    ui_click_logged "Browser arrow $1"
  fi
}

# since pattern: the lines since the mark that hold the pattern.
since() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1"; }

ui_start_display

echo "--- 1. A drag through a clear way: the view answers while its preview checks"
export MITCAD_TEST_RECOMPUTE_DELAY_MS="drag preview=1500"
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F4.b0 in O2 at" "the crank is shown"
ui_sync
ui_mark
read -r fx fy <<< "$(ui_logged_at "Body F4.b0 in O2")"
xdotool mousemove "$fx" "$fy" mousedown 1
for i in 1 2 3 4 5 6; do
  xdotool mousemove $((fx + 10 * i)) $((fy - 20 * i))
  sleep 0.05
done
ui_expect_new "Drag of Crank:1 started" "the drag takes the crank"
ui_expect_new "Computing drag preview started" "the preview is a job"
ui_sync
# The sync key was answered while the first preview's check still ran.
lines=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
synced=$(grep -n '^Sync [0-9]*$' <<< "$lines" | tail -1 | cut -d: -f1)
done_at=$(grep -n '^Computing drag preview done' <<< "$lines" | head -1 | cut -d: -f1)
[ -n "$synced" ] || ui_fail "the sync key was not answered during the drag"
if [ -n "$done_at" ] && [ "$done_at" -lt "$synced" ]; then
  ui_fail "the view answered only after the preview's check (line $done_at, sync at line $synced)"
fi
echo "ok   the view answered while the preview checked"
ui_expect_new "Computing drag preview done" "the preview shown" 30
xdotool mouseup 1
ui_expect_new "Dragged Crank:1 to (" "the release kept" 30
dragged=$(since "Dragged Crank:1 to (" | tail -1)
[[ $dragged == *"Joint1 rz "* && $dragged == *"Joint2 tx "* ]] ||
  ui_fail "the release did not keep both linked joints: '$dragged'"
echo "ok   both linked joints moved ($dragged)"
since "stopped at contact" && ui_fail "a clear way stopped at a contact"
since "to where it touches" && ui_fail "a clear way stopped at a contact"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "the link holds where the drag left it" \
  '{"expect": {"query": {"query": "joints"}, "result": {"links": [{"name": "MotionLink1", "solved": true}]}}}'
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Drag Crank:1" "one undo step"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "one undo step took both back" "$AT_START"
ui_stop_app

echo "--- 2. Ends checked: a drag far round stops where the rack touches a wall"
unset MITCAD_TEST_RECOMPUTE_DELAY_MS
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F4.b0 in O2 at" "the crank is shown"
ui_expect_log "Browser Root/Contact Sets at" "the browser's Contact Sets folder"
unfold "Root/Contact Sets"
ui_expect_log "Browser Root/Contact Sets/Ends at" "the browser lists Ends"
ui_mark
ui_step "Ends' menu"                     ui_click_logged "Browser Root/Contact Sets/Ends" 3
ui_expect_new "Context menu: Edit Ends" "the set's menu"
ui_step "edit"                           ui_menu_choose "Edit Ends"
ui_expect_new "Editing analysis Ends with Contact Set" "the set in its panel"
ui_step "not suppressed"                 ui_click_logged "Panel Contact Set input suppressed"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Edited contact set Ends" "edited"
ui_sync
ui_mark
ui_step "drag the crank far round"       ui_drag_from "Body F4.b0 in O2" 60 -160
ui_expect_new "Dragged Crank:1 to where it touches: " "the release stopped at the contact" 30
since "Dragged Crank:1 to where it touches: " | grep -q "Wall:1\|Back:1" ||
  ui_fail "the contact named is not the rack's with a wall"
tx=$(since "Dragged Crank:1 to (" | tail -1 | sed -n 's/.*Joint2 tx \([-0-9.]*\) mm.*/\1/p')
awk -v v="$tx" 'BEGIN { if (v < 0) v = -v; exit !(v != "" && v >= 0.98 && v <= 1.02) }' ||
  ui_fail "the rack did not stop 1 mm along, at the wall: '$tx'"
echo "ok   the rack stopped at the wall ($tx mm)"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Drag Crank:1" "undone"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "back at the start, Ends checked" \
  "$AT_START"',
   {"expect": {"query": {"query": "contact_sets"}, "result": [{"name": "Gears", "suppressed": false}, {"name": "Ends", "suppressed": false}]}}'
ui_stop_app

echo "--- 3. Cancelled while the release checks: nothing moves"
export MITCAD_TEST_RECOMPUTE_DELAY_MS="drag_occurrence=3000"
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F4.b0 in O2 at" "the crank is shown"
ui_sync
crank_at=$(grep -F "Body F4.b0 in O2 at " "$UI_LOG" | tail -1)
ui_mark
ui_step "drag the crank"                 ui_drag_from "Body F4.b0 in O2" 20 -40
ui_expect_new "Computing drag_occurrence started" "the release is a job"
ui_expect_new "Progress dialog shown: drag_occurrence" "its progress dialog"
ui_focus_dialog '^Computing$'
ui_key Escape
ui_expect_new "Computing drag_occurrence cancelled after" "the release cancelled" 10
ui_wait_idle
xdotool search --onlyvisible --name '^Computing$' > /dev/null 2>&1 && ui_fail "the progress dialog stayed"
since "Dragged Crank:1" && ui_fail "the drag was kept after the cancel"
since "Command drag_occurrence cancelled" > /dev/null || ui_fail "the release was not cancelled as a command"
echo "ok   the dialog went and the drag was not kept"
# The design is unchanged (a save would write nothing): the crank is shown
# where it was before the drag.
ui_sync
now_at=$(grep -F "Body F4.b0 in O2 at " "$UI_LOG" | tail -1)
[ -n "$crank_at" ] && [ "$now_at" = "$crank_at" ] ||
  ui_fail "the crank is not shown where it was: '$now_at', before the drag '$crank_at'"
echo "ok   nothing moved ($now_at)"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI contact drag test"
