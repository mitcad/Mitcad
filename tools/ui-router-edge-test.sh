#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/RouterEdgeCommand.cpp app/commands/ModifyCommands.cpp
# check-all sources: core/model/src/features/router_edge.rs core/cam/src/router.rs
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-lib.sh tools/ui-scripts/router-edge.mitcad-ui
# Router Edge (mitcad#2604, step 6; the Solid tab's Modify group) through
# the real UI: the input script tools/ui-scripts/router-edge.mitcad-ui on the
# demo block (the block's top as the face the router sits on, its top front
# edge, a chamfer bit 30 across, 5 deep: the edge bevelled 5 x 5 along its
# 60, RouterEdge1 in the timeline, one undo step).
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-router-edge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test router-edge "the block's top front edge bevelled by a chamfer bit"
