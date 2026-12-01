#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WoodJointCommands.cpp app/commands/MortiseTenonCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp core/model/src/features/wood_joint.rs
# check-all sources: core/model/src/features/mortise_tenon tools/cli
# Wood Joint between timber members placed as sibling components, as Build
# places them (mitcad#2825), through the real UI, with the volumes the model
# reports. mitcad-cli makes two components placed once each in the root:
# Rail (C1, O1), a rail 100 long, 20 across and 60 high (Box1 F1 Body1,
# 120000 mm3) placed so that its end face side1 stands at x = -10, and Post
# (C2, O2), a post 40 x 12 x 40 (Box2 F2 Body2, 19200 mm3) from x = 0 on, in
# front of the middle of the rail's end (the boards of
# tools/ui-wood-joint-test.sh, each in a component of its own).
#   1. Wood Joint, Type Dado: the rail's end face clicked where Rail:1 shows
#      it, the post picked where Post:1 shows it as the Other Part, Depth
#      30: the preview is computed (no same-component refusal). OK: the
#      joint goes into the root, which holds both members; the rail's whole
#      end grows 30, 20 60 30 = 36000 mm3; the post loses the housing from
#      its front to 20.1 (the depth and the clearance past the rail's end),
#      all of its 12 x 40 there: 20.1 12 40 = 9648 mm3. No body is added.
#   2. WoodJoint1 edited to 25 deep: both members built again (20 60 25 =
#      30000 mm3 of end, 15.1 12 40 = 7248 mm3 of housing).
#   3. Undo twice: the edit, then the joint, each one step; both members as
#      they were.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wood-joint-members-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-wood-joint-members.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Rail", "transform": {"translation": [-110, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 100, "width": 20, "height": 60, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "create_component", "name": "Post", "transform": {"translation": [0, 4, 0]}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 40, "width": 12, "height": 40, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$WORK/members.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli model"; }

ui_start_display
ui_start_app --open "$WORK/members.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: " "the members shown"
ui_expect_log "Body F2.b0 in O2 at " "the post shown where Post:1 places it"

echo "--- 1. A dado from the rail's end into the post, each in its component"
ui_mark
ui_step "Wood Joint"                       ui_command "Wood Joint"
ui_expect_new "Command Wood Joint started" "the panel opened"
ui_expect_new "Pick places:" "the picks are logged"
ui_step "click the rail's end face"        ui_click_pick "face F1.b0/F1:side1"
ui_expect_new "Wood Joint End Face: 1 face" "the end face picked"
ui_step "pick the post"                    ui_click_logged "Body F2.b0 in O2"
ui_expect_new "Wood Joint Other Part: 1 body [body F2.b0 in O2]" "the post picked where Post:1 shows it"
ui_mark
ui_step "depth 30"                         ui_type_in "Panel Wood Joint input depth" "30"
ui_expect_new "Preview Wood Joint: ok" "previewed"
since_mark | grep -qF "same component" && ui_fail "the panel refused members of two components"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added wood joint (Dado)" "the joint added"
ui_expect_volume "Body Body1 (F1.b0): volume 120000.000 -> \([0-9.]*\) mm3" 156000 "the rail's end grown"
ui_expect_volume "Body Body2 (F2.b0): volume 19200.000 -> \([0-9.]*\) mm3" 9552 "the post's housing"
ui_expect_log "Timeline WoodJoint1 at " "the joint in the timeline"
since_mark | grep -qF "New body " && ui_fail "the joint added a body"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 2. Edited to 25 deep: both members again"
ui_mark
ui_step "edit WoodJoint1"                  ui_double_click_logged "Timeline WoodJoint1"
ui_expect_new "Editing F3 with Wood Joint" "the joint opens for editing"
ui_expect_new "Wood Joint Other Part: 1 body [body F2.b0 in O2]" "the post loaded where Post:1 shows it"
ui_mark
ui_step "depth 25"                         ui_type_in "Panel Wood Joint input depth" "25"
ui_expect_new "Preview Wood Joint: ok" "the edit previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "the joint edited"
ui_expect_volume "Body Body1 (F1.b0): volume 156000.000 -> \([0-9.]*\) mm3" 150000 "the shorter end"
ui_expect_volume "Body Body2 (F2.b0): volume 9552.000 -> \([0-9.]*\) mm3" 11952 "the shallower housing"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 3. Undo: the edit, then the joint, one step each"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_volume "Body Body1 (F1.b0): volume 150000.000 -> \([0-9.]*\) mm3" 156000 "the edit undone"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_volume "Body Body1 (F1.b0): volume 156000.000 -> \([0-9.]*\) mm3" 120000 "the joint undone: the rail"
ui_expect_volume "Body Body2 (F2.b0): volume 9552.000 -> \([0-9.]*\) mm3" 19200 "the joint undone: the post"

ui_finish "UI wood joint members test"
