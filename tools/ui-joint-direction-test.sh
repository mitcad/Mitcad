#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp core/model/src/joints.rs
# check-all sources: core/model/src/features/joint.rs
# A joint origin on a vertex aimed along an edge (mitcad#3185, GitHub
# mitcad/Mitcad#1044) through the real UI, on a design mitcad-cli makes:
# Plate:1 (a 40 x 40 x 10 block, grounded) and Pin:1 (a 10 x 10 x 20 block
# at x = 100):
#   - Joint: origin A on a vertex of the pin, origin B on a vertex of the
#     plate; Direction B shows once both are picked, takes an edge of the
#     plate, and the preview places the pin with B's Z axis along it;
#     Reverse turns it the other way. The saved design, checked by
#     mitcad-cli: the joint holds, origin B keeps its direction, reversed.
#   - The joint edited from the timeline: Direction B and Reverse come from
#     the joint; Reverse off is kept.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-direction-test.sh [screenshot.png]
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-joint-direction.XXXXXX)
FILE=$WORK/joint-direction.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Plate (C1, Plate:1 O1): Sketch1 F1, Extrude1 F2 (body Plate); Pin (C2,
# Pin:1 O2): Sketch2 F3, Extrude2 F4 (body Pin).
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
  {"cmd": "ground_occurrence", "occurrence": "Plate:1"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# check "description" expectations...: the saved design opened by mitcad-cli,
# with the script's expectations (reference/core.md, "Scripts").
check() {
  local description=$1; shift
  local IFS=,
  echo "[$*]" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$description"; }
  echo "ok   $description"
}

save() {
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $FILE" "saved"
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_step "the Assembly tab"               ui_click_tab ASSEMBLY

echo "--- Joint: the pin's vertex onto the plate's, B along an edge of the plate"
ui_mark
ui_step "joint (the Assembly tab)"       ui_click_logged "Ribbon button assemble.joint"
ui_expect_new "Command Joint started" "Joint started"
ui_expect_new "Pick places:" "Joint logs where its picks are"
ui_step "pick a vertex of the pin"       ui_click_pick "vertex F4.b0/"
ui_expect_log "Joint Origin A: 1 vertex [vertex " "origin A on a vertex of the pin"
ui_mark
ui_step "pick a vertex of the plate"     ui_click_pick "vertex F2.b0/"
ui_expect_log "Joint Origin B: 1 vertex [vertex " "origin B on a vertex of the plate"
ui_expect_new "Preview Joint: ok" "previewed"
ui_expect_new "Panel Joint input b_direction at" "Direction B shows for a vertex"
ui_mark
ui_step "the Direction B input"          ui_click_logged "Panel Joint input b_direction"
ui_expect_new "Pick places:" "Direction B logs where its picks are"
ui_mark
ui_step "pick an edge of the plate"      ui_click_pick "edge F2.b0/"
ui_expect_log "Joint Direction B: 1 edge [edge " "Direction B on an edge of the plate"
ui_expect_new "Preview Joint: ok" "previewed along the edge"
ui_expect_log "Panel Joint input b_reverse at" "Reverse shows with a direction"
ui_mark
ui_step "reverse"                        ui_click_logged "Panel Joint input b_reverse"
ui_expect_log "Joint: Reverse = on" "reversed"
ui_expect_new "Preview Joint: ok" "previewed the other way"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Added joint Joint1 (rigid): placed" "the pin placed by the joint"
ui_expect_new "Added Joint as F5" "Joint1 is F5"
save
check "origin B keeps its direction, reversed" \
  '{"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "Joint1", "kind": "rigid", "state": "placed", "b": {"direction": {"geometry": {"body": "F2.b0"}, "reverse": true}}}]}}}'
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- Joint1 edited from the timeline: the direction comes back, Reverse off"
ui_mark
ui_step "double-click Joint1"            ui_double_click_logged "Timeline Joint1"
ui_expect_new "Editing F5 with Joint" "editing Joint1"
ui_expect_new "Joint Direction B: 1 edge [edge " "Direction B came from the joint"
ui_expect_log "Panel Joint input b_reverse at" "Reverse shows"
ui_mark
ui_step "reverse off"                    ui_click_logged "Panel Joint input b_reverse"
ui_expect_log "Joint: Reverse = off" "not reversed"
ui_expect_new "Preview Joint: ok" "previewed"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Edited F5" "Joint1 edited"
save
check "origin B keeps its direction, not reversed" \
  '{"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "Joint1", "state": "placed", "b": {"direction": {"geometry": {"body": "F2.b0"}}}}]}}}'

ui_finish "UI joint direction test"
