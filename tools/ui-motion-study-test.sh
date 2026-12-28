#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/motion app/MainWindowMotion.cpp app/browser
# check-all sources: core/model/src/motion.rs core/model/src/document/motion.rs tools/cli
# Motion studies (mitcad#454) through the real UI, on a design mitcad-cli
# makes: Plate:1 (a 40 x 40 x 10 block, grounded), Pin:1 (a 10 x 10 x 20
# block) sliding along x on the plate (Joint1), Knob:1 (a 10 x 10 x 5
# block) turning on the plate (Joint2), and the study Open keying both: the
# pin 15 mm and the knob 90 degrees at step 20 of 20; the study Swing of
# 100 steps keys the knob 0 degrees at step 0.
#   - The browser's Motion Studies folder lists the study.
#   - Motion Study (search) opens its panel, and so does its button on the
#     Assembly tab (Inspect, mitcad#7585); Play plays it to its last step,
#     the joints following (previews only: no undo step).
#   - Keep Position plays the study to the shown step in the design: Undo
#     takes it back in one step and then has nothing left, Redo gives it
#     again; saved and checked by mitcad-cli.
#   - Add Key at step 0 with a value typed.
#   - Keys at later steps (mitcad#3728): Swing's knob keyed 0, 60, 0, -60
#     and 0 degrees at steps 0, 25, 50, 75 and 100, the step slider moved
#     with the keyboard (Alt+S) and its frame shown before each key; every
#     key kept and listed, the frames between them on the keys' line, the
#     keys saved and listed again when the study opens again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-motion-study-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-motion.XXXXXX)
FILE=$WORK/study.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Each body named after its component (mitcad#5791): Plate (O1): F1, F2;
# Pin (O2): F3, F4; Knob (O3): F5, F6; Joint1 F7 (slider along x), Joint2 F8 (revolute, off the
# plate's middle so that the pin and the knob stand apart).
sed "s/RECT/$RECT/g" > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Plate"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Pin", "transform": {"translation": [100, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Knob", "transform": {"translation": [0, 100, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Plate:1"},
  {"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true, "position": {"tx": 0},
    "a": {"occurrence": "Pin:1", "geometry": {"body": "F4.b0", "face": "F4:start(RECT)"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [10, 10, 10]}}},
  {"cmd": "add_joint", "kind": "revolute", "flip": true, "position": {"rz": 0},
    "a": {"occurrence": "Knob:1", "geometry": {"body": "F6.b0", "face": "F6:start(RECT)"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [30, 30, 10]}}},
  {"cmd": "add_motion_study", "name": "Open", "steps": 20, "keys": [
    {"joint": "Joint1", "motion": "tx", "points": [[0, 0], [20, 15]]},
    {"joint": "Joint2", "motion": "rz", "points": [[0, 0], [20, "90 deg"]]}]},
  {"cmd": "add_motion_study", "name": "Swing", "steps": 100, "keys": [
    {"joint": "Joint2", "motion": "rz", "points": [[0, 0]]}]}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# check "description" '{"expect": ...}': mitcad-cli checks the saved design.
check() {
  printf '[%s]\n' "$2" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$1"; }
  echo "ok   $1"
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Motion Studies at" "the browser's Motion Studies folder"
# A design longer than the browser opens folded below the root (mitcad#426).
if ! grep -q "Browser Root/Motion Studies/Open at" "$UI_LOG"; then
  ui_step "open the folder"              ui_click_logged "Browser arrow Root/Motion Studies"
fi
ui_expect_log "Browser Root/Motion Studies/Open at" "the browser lists the study"

echo "--- Motion Study: play the study"
ui_mark
ui_step "motion study (search)"          ui_command "Motion Study"
ui_expect_new "Motion study Open opened: 20 steps, 2 keys" "the study's panel"
ui_focus_dialog "Motion Study"
ui_mark
ui_step "close (Esc)"                    ui_key Escape
ui_expect_new "Motion study Open closed" "closed"
ui_focus_main
ui_mark
ui_step "the Assembly tab"               ui_click_tab ASSEMBLY
ui_expect_new "Ribbon button assemble.motion_study at" "its button on the Assembly tab"
ui_mark
ui_step "motion study (its button)"      ui_click_logged "Ribbon button assemble.motion_study"
ui_expect_new "Motion study Open opened: 20 steps, 2 keys" "the same panel from the button"
ui_focus_dialog "Motion Study"
ui_mark
ui_step "play (Alt+P)"                   ui_key alt+p
ui_expect_new "Playing Open from step 0" "playing"
ui_expect_new "Played Open to step 20: Joint1 tx 15 mm, Joint2 rz 90 deg" "played to the end, both joints keyed" 60

echo "--- Keep Position"
ui_mark
ui_step "keep (Alt+T)"                   ui_key alt+t
ui_expect_new "Kept Open at step 20: Joint1 tx 15 mm, Joint2 rz 90 deg" "kept in the design"
ui_expect_new "Motion study Open closed" "the panel closed"
ui_focus_main
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Play Open" "Keep Position undone in one step"
ui_focus_main
ui_mark
ui_step "undo again (Ctrl+Z)"            ui_key ctrl+z
ui_focus_main
ui_expect_none "Undo: " "nothing else to undo: the playback made no undo step"
ui_mark
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_expect_new "Redo: Play Open" "the kept position again"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "the joints at the study's last step" \
  '{"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "Joint1", "values": {"tx": 15}}, {"name": "Joint2", "values": {"rz": 1.5707963267948966}}]}}}'

echo "--- A key added at step 0"
ui_mark
ui_step "open the study (double-click)"  ui_double_click_logged "Browser Root/Motion Studies/Open"
ui_expect_new "Motion study Open opened: 20 steps, 2 keys" "the panel again"
ui_focus_dialog "Motion Study"
ui_step "the value field (Alt+V)"        ui_key alt+v
ui_type_text "5 mm"
ui_mark
ui_step "add key (Alt+K)"                ui_key alt+k
ui_expect_new "Key added to Open: Joint1 tx at step 0: 5 mm" "the pin keyed at 5 mm at step 0"
ui_step "close (Esc)"                    ui_key Escape
ui_expect_new "Motion study Open closed" "closed"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "the key in the file" \
  '{"expect": {"query": {"query": "motion_studies"}, "result": [{"name": "Open", "keys": [{"motion": "tx", "points": [[0, 5], [20, 15]]}, {"motion": "rz"}]}, {"name": "Swing"}]}}'

echo "--- Keys at later steps of a 100-step study (mitcad#3728)"
ui_mark
ui_step "open Swing (double-click)"      ui_double_click_logged "Browser Root/Motion Studies/Swing"
ui_expect_new "Motion study Swing opened: 100 steps, 1 keys" "the 100-step study's panel"
ui_expect_new "Keys of Joint2 rz in Swing: 0: 0 deg" "its one key, the knob's turn"
ui_focus_dialog "Motion Study"
# key_at "keys" step "value": the slider moved by the keys (Alt+S gives it
# the keyboard; none: where it is) to the step, whose frame is shown, the
# value typed and keyed there (Add Key), the knob's turn chosen as the
# study's first keyed motion.
key_at() {
  if [ -n "$1" ]; then
    ui_mark
    # shellcheck disable=SC2086 # the keys, one word each
    ui_step "step $2 (Alt+S, $1)"        ui_key alt+s $1
    ui_expect_new "Motion study Swing shows step $2: Joint2 rz" "the slider and the frame at step $2"
  fi
  ui_step "the value field (Alt+V)"      ui_key alt+v
  ui_type_text "$3"
  ui_mark
  ui_step "add key (Alt+K)"              ui_key alt+k
  ui_expect_new "Key added to Swing: Joint2 rz at step $2: $3" "keyed $3 at step $2"
}
key_at "" 0 "0 deg"
key_at "Page_Up Page_Up Right Right Right Right Right" 25 "60 deg"
key_at "Page_Up Page_Up Right Right Right Right Right" 50 "0 deg"
key_at "Page_Up Page_Up Right Right Right Right Right" 75 "-60 deg"
key_at "End" 100 "0 deg"
ui_expect_log "Keys of Joint2 rz in Swing: 0: 0 deg, 25: 60 deg, 50: 0 deg, 75: -60 deg, 100: 0 deg" \
  "all five keys kept in the knob's row"

echo "--- The motion along the keys"
ui_mark
ui_step "step 0 (Alt+S, Home)"           ui_key alt+s Home
ui_expect_new "Motion study Swing shows step 0: Joint2 rz 0 deg" "step 0: 0 degrees"
ui_step "step 40 (Page Up x4)"           ui_key Page_Up Page_Up Page_Up Page_Up
ui_expect_new "Motion study Swing shows step 40: Joint2 rz 24 deg" "step 40: 24 degrees, back from 60"
ui_step "step 60 (Page Up x2)"           ui_key Page_Up Page_Up
ui_expect_new "Motion study Swing shows step 60: Joint2 rz -24 deg" "step 60: -24 degrees, on to -60"
ui_step "step 75 (Page Up, Right x5)"    ui_key Page_Up Right Right Right Right Right
ui_expect_new "Motion study Swing shows step 75: Joint2 rz -60 deg" "step 75: -60 degrees"
ui_mark
ui_step "keep (Alt+T)"                   ui_key alt+t
ui_expect_new "Kept Swing at step 75: Joint2 rz -60 deg" "kept at step 75"
ui_expect_new "Motion study Swing closed" "the panel closed"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "the five keys in the file" \
  '{"expect": {"query": {"query": "motion_studies"}, "result": [{"name": "Open"}, {"name": "Swing", "steps": 100, "keys": [{"motion": "rz", "points": [[0, 0], [25, 1.0471975511965976], [50, 0], [75, -1.0471975511965976], [100, 0]]}]}]}}'

echo "--- The saved study opened again"
ui_mark
ui_step "open Swing (double-click)"      ui_double_click_logged "Browser Root/Motion Studies/Swing"
ui_expect_new "Motion study Swing opened: 100 steps, 1 keys" "the panel again"
ui_expect_new "Keys of Joint2 rz in Swing: 0: 0 deg, 25: 60 deg, 50: 0 deg, 75: -60 deg, 100: 0 deg" \
  "the five keys listed"
ui_focus_dialog "Motion Study"
ui_step "close (Esc)"                    ui_key Escape
ui_expect_new "Motion study Swing closed" "closed"
ui_focus_main

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI motion study test"
