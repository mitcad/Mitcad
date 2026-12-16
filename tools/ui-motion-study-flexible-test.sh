#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/motion/MotionStudyDialog.cpp app/motion/MotionStudyDialog.hpp app/MainWindowMotion.cpp
# check-all sources: core/model/src/motion.rs core/model/src/document/motion.rs core/model-api/src/motion.rs
# check-all sources: core/model/src/document/flexible.rs core/model/src/document/link_tree.rs tools/cli
# The Motion Study window keys a joint of a flexible occurrence for that
# occurrence alone (mitcad#4999), on designs mitcad-cli makes: slider.mitcad
# (Barrel:1, a 20 x 20 x 40 block, grounded; Rod:1, a 6 x 6 x 60 block in
# it, sliding along z on the joint Rod stroke, limited to 0 to 50 mm) and
# design.mitcad, which links slider.mitcad with its components as
# Cylinder:1 (read only), made Flexible, with the study Out of 10 steps
# and no keys.
#   - The window offers the slider's joint in Cylinder:1, not the read-only
#     joint alone (keyed without the occurrence, it could not be played).
#   - Add Key keys it for Cylinder:1: 0 mm at step 0, 40 mm at step 10 and
#     30 mm at step 5; the list names the occurrence in the key's row.
#   - Remove Key removes the key at step 5 of that row, with its occurrence.
#   - Play plays the study from step 5 to step 10, the rod moving out in
#     Cylinder:1; Keep Position keeps it there (one undo step), saved and
#     checked by mitcad-cli: the key with its occurrence in the file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-motion-study-flexible-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-motion-study-flexible.XXXXXX")
SLIDER=$WORK/slider.mitcad
FILE=$WORK/design.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Barrel (O1): F1, F2 (its block); Rod (O2): F3, F4 (its block); the
# slider Rod stroke from the Rod's xy plane to the Barrel's.
sed "s/RECT/$RECT/g" > "$WORK/slider.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Barrel"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-10, -10], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 40}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Rod"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-3, -3], "width": 6, "height": 6},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 60}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Barrel:1"},
  {"cmd": "add_joint", "kind": "slider", "slide_axis": "z", "name": "Rod stroke",
    "a": {"occurrence": "Rod:1", "geometry": "xy"}, "b": {"occurrence": "Barrel:1", "geometry": "xy"},
    "limits": {"tz": {"min": 0, "max": 50, "rest": 0}}},
  {"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "Rod stroke", "solved": true}]}}}
]
EOF
"$CLI" run "$WORK/slider.json" --save "$SLIDER" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the slider design"; }

sed "s|SLIDER|$SLIDER|g" > "$WORK/design.json" << 'EOF'
[
  {"cmd": "insert_component", "path": "SLIDER", "name": "Cylinder"},
  {"cmd": "set_occurrence_flexible", "occurrence": "Cylinder:1"},
  {"cmd": "add_motion_study", "name": "Out", "steps": 10},
  {"expect": {"query": {"query": "joints"}, "result": {"flexible": [{"name": "Cylinder:1"}]}}}
]
EOF
"$CLI" run "$WORK/design.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the design linking it"; }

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

echo "--- The window offers the joint in its flexible occurrence"
ui_mark
ui_step "motion study (search)"          ui_command "Motion Study"
ui_expect_new "Motion study Out opened: 10 steps, 0 keys" "the study's panel"
ui_expect_new "Joint motions to key in Out: Rod stroke tz in Cylinder:1" \
  "the slider's joint offered in Cylinder:1"
if grep -E "^Joint motions to key in Out: " "$UI_LOG" | tail -1 | grep -qE "(: |, )Rod stroke tz(,|$)"; then
  ui_fail "the read-only joint is offered without its occurrence"
fi
ui_focus_dialog "Motion Study"

echo "--- Add Key for Cylinder:1"
ui_step "the joint box (Alt+J, End)"     ui_key alt+j End
ui_step "the value field (Alt+V)"        ui_key alt+v
ui_type_text "0 mm"
ui_mark
ui_step "add key (Alt+K)"                ui_key alt+k
ui_expect_new "Key added to Out: Rod stroke tz in Cylinder:1 at step 0: 0 mm" "keyed 0 mm at step 0 in Cylinder:1"
ui_mark
ui_step "step 10 (Alt+S, End)"           ui_key alt+s End
ui_expect_new "Motion study Out shows step 10: Rod stroke in Cylinder:1 tz 0 mm" "step 10, the rod in"
ui_step "the value field (Alt+V)"        ui_key alt+v
ui_type_text "40 mm"
ui_mark
ui_step "add key (Alt+K)"                ui_key alt+k
ui_expect_new "Key added to Out: Rod stroke tz in Cylinder:1 at step 10: 40 mm" "keyed 40 mm at step 10"
ui_expect_new "Keys of Rod stroke tz in Cylinder:1 in Out: 0: 0 mm, 10: 40 mm" "both keys in the occurrence's row"
ui_mark
ui_step "step 5 (Alt+S, Home, Right x5)" ui_key alt+s Home Right Right Right Right Right
ui_expect_new "Motion study Out shows step 5: Rod stroke in Cylinder:1 tz 20 mm" "step 5: the rod half way"
ui_step "the value field (Alt+V)"        ui_key alt+v
ui_type_text "30 mm"
ui_mark
ui_step "add key (Alt+K)"                ui_key alt+k
ui_expect_new "Keys of Rod stroke tz in Cylinder:1 in Out: 0: 0 mm, 5: 30 mm, 10: 40 mm" "a third key at step 5"

echo "--- Remove Key"
ui_mark
ui_step "remove key (Alt+R)"             ui_key alt+r
ui_expect_new "Key removed from Out: Rod stroke in Cylinder:1 tz at step 5" \
  "the row names the occurrence; its key at step 5 removed"
ui_expect_new "Keys of Rod stroke in Cylinder:1 tz in Out: 0: 0 mm, 10: 40 mm" "the other two keys kept"

echo "--- Play and Keep Position"
ui_mark
ui_step "play (Alt+P)"                   ui_key alt+p
ui_expect_new "Playing Out from step 5" "playing"
ui_expect_new "Played Out to step 10: Rod stroke in Cylinder:1 tz 40 mm" "the rod out 40 mm in Cylinder:1" 60
if grep -E "^Undo: " "$UI_LOG" | tail -1 | grep -q "Out"; then
  ui_fail "the playback left an undo step"
fi
ui_mark
ui_step "keep (Alt+T)"                   ui_key alt+t
ui_expect_new "Kept Out at step 10: Rod stroke in Cylinder:1 tz 40 mm" "kept in the design"
ui_expect_new "Motion study Out closed" "the panel closed"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
check "the key with its occurrence in the file" \
  '{"expect": {"query": {"query": "motion_studies"}, "result": [{"name": "Out", "keys": [{"joint_name": "Rod stroke", "occurrence_name": "Cylinder:1", "motion": "tz", "points": [[0, 0], [10, 40]]}]}]}}'
check "the saved study plays for Cylinder:1" '{"cmd": "play_study", "study": "Out", "step": 5}'

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI motion study of a flexible occurrence test"
