#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/RouterEdgeCommand.cpp app/commands/ModifyCommands.cpp
# check-all sources: core/model/src/features/router_edge.rs core/cam/src/router.rs
# Router Edge (mitcad#2604, step 6; the Solid tab's Modify group) through
# the real UI, on the demo block (60 x 40 x 20 mm, Body1, F2.b0, 48000
# mm3): the block's top picked as the face the router sits on, its top
# front edge, Profile Chamfer with a Diameter of 30, the Bearing Diameter
# as it comes (12.7 mm) and a Depth of 5: OK bevels the edge 5 x 5 along
# its 60 (750 mm3; tools/cli/tests/router_edge.json works the chamfer out
# on a longer board), and RouterEdge1 is in the timeline.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-router-edge-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
TOP="F2:end($R)"
FRONT='F2:side(c1[c4,c2])'

ui_start_display
ui_start_app --demo --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6

echo "--- Router Edge: a chamfer bit along the top front edge"
ui_mark
ui_step "Router Edge"                      ui_command "Router Edge"
ui_expect_new "Command Router Edge started" "the panel opened" 30
ui_expect_new "Pick places:" "the picks are logged" 30
ui_mark
ui_step "click the top"                    ui_click_pick "face F2.b0/$TOP"
ui_expect_new "Router Edge Face: 1 face" "the top picked" 30
ui_expect_new "Pick edge F2.b0/E{$TOP|$FRONT} at " "the edges' places logged" 30
ui_step "click the top front edge"         ui_click_pick "edge F2.b0/E{$TOP|$FRONT}"
ui_expect_new "Router Edge Edges: 1 edge" "the edge picked" 30
ui_step "Profile Chamfer"                  ui_choose_text "Panel Router Edge input profile" "Chamfer"
ui_step "diameter 30"                      ui_type_in "Panel Router Edge input diameter" "30"
ui_step "depth 5"                          ui_type_in "Panel Router Edge input depth" "5"
ui_expect_new "Preview Router Edge: ok" "the cut previewed" 30
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added router edge (Chamfer) along edges" "the router edge added" 30
ui_expect_volume "Body Body1 (F2.b0): volume 48000.000 -> \([0-9.]*\) mm3" 47250 "the edge bevelled 5 x 5 along 60"
ui_expect_log "Timeline RouterEdge1 at" "RouterEdge1 in the timeline"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI router edge test"
