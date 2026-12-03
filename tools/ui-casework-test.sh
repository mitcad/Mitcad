#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CaseworkCommand.cpp core/model-api/src/casework.rs
# check-all sources: core/model/src/features/wood_joint.rs app/framework/CommandSession.cpp tools/cli
# Casework (mitcad#2604, step 3; the Build tab's Profile group) through the
# real UI, with the volumes the model reports (the arithmetic is
# tools/cli/tests/casework.json's), on an empty design mitcad-cli makes:
#   1. Casework, Type Box, 200 x 120 x 80, Thickness empty (10 mm, the
#      type's), Joint Depth 4, Corner Joint Rabbet, the bottom in a groove
#      (as it comes), Lid Sliding. OK: the box in a component of its own, the
#      sliding lid 188 x 114 x 6 in its grooves (128592 mm3), the front lower
#      by the lid and rabbeted into the sides, less the bottom's groove
#      (124941.04 mm3), each side less its rabbets and grooves (84503.477
#      mm3).
#   2. Casework, Type Cabinet, 400 x 300 x 600, 1 shelf (in dados, as it
#      comes), the back in rabbets: the bottom 364 x 294 x 18 grown 6 into
#      each side (1989792 mm3), the back (1353600 mm3), each side less its
#      housings (3120146.224 mm3).
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-casework-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-casework.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

echo '[]' > "$WORK/model.json"
"$CLI" run "$WORK/model.json" --save "$WORK/empty.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli model"; }

ui_start_display
ui_start_app --open "$WORK/empty.mitcad"

echo "--- 1. A box with rabbeted corners, its bottom in a groove and a sliding lid"
ui_mark
ui_step "Casework"                         ui_command "Casework"
ui_expect_new "Command Casework started" "the panel opened"
ui_step "Type Box"                         ui_choose_text "Panel Casework input type" "Box"
ui_step "width 200"                        ui_type_in "Panel Casework input width" "200"
ui_step "depth 120"                        ui_type_in "Panel Casework input depth" "120"
ui_step "height 80"                        ui_type_in "Panel Casework input height" "80"
ui_step "joint depth 4"                    ui_type_in "Panel Casework input joint_depth" "4"
ui_step "Corner Joint Rabbet"              ui_choose_text "Panel Casework input corner" "Rabbet"
ui_step "Lid Sliding"                      ui_choose_text "Panel Casework input lid" "Sliding"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Casework box, 200" "the box made"
ui_expect_volume "New body Lid (F[0-9]*\.b0): volume \([0-9.]*\) mm3" 128592 "the sliding lid"
ui_expect_volume "New body Front (F[0-9]*\.b0): volume \([0-9.]*\) mm3" 124941.04 "the lower front"
ui_expect_volume "New body Left Side (F[0-9]*\.b0): volume \([0-9.]*\) mm3" 84503.477 "a side"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 2. A cabinet with a shelf in dados and a back in rabbets"
ui_mark
ui_step "Casework"                         ui_command "Casework"
ui_expect_new "Command Casework started" "the panel opened again"
ui_step "Type Cabinet"                     ui_choose_text "Panel Casework input type" "Cabinet"
ui_step "width 400"                        ui_type_in "Panel Casework input width" "400"
ui_step "depth 300"                        ui_type_in "Panel Casework input depth" "300"
ui_step "height 600"                       ui_type_in "Panel Casework input height" "600"
ui_step "joint depth 6"                    ui_type_in "Panel Casework input joint_depth" "6"
ui_step "one shelf"                        ui_type_in "Panel Casework input shelves" "1"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Casework cabinet, 400" "the cabinet made"
ui_expect_volume "New body Bottom (F[0-9]*\.b0): volume \([0-9.]*\) mm3" 1989792 "the bottom in its rabbets"
ui_expect_volume "New body Back (F[0-9]*\.b0): volume \([0-9.]*\) mm3" 1353600 "the back in its rabbets"
ui_expect_volume "New body Left Side (F[0-9]*\.b0): volume \([0-9.]*\) mm3" 3120146.224 "a side with its housings"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI casework test"
