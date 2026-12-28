#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcpNavigation.cpp app/MainWindowMcpUi.cpp app/MainWindowMcp.cpp app/mcp
# check-all sources: app/view/CameraMotionView.cpp app/view/LatestPose.hpp app/view/SpaceMouseView.cpp app/OcctViewer.cpp
# check-all sources: core/mcp core/ffi/src/mcp.rs tools/cli tools/ui-mcp-navigation.py tools/ui-mcp-live.py
# Scene-aware navigation over live MCP (mitcad#3224, GitHub
# mitcad/Mitcad#934) through the real UI on Xvfb and the actual bridge,
# `mitcad-cli mcp --connect`: the flow of tools/ui-mcp-navigation.py on a
# design with a 20 mm cube and a 10 mm cube in a turned and moved
# occurrence, the pointer moved with xdotool:
#   - ui_camera's viewport: the pointer at a known point in the view's
#     normalized coordinates, null outside the view;
#   - ui_pick: a known point on the cube from above (point, normal, body,
#     box), the pointer's point, a miss, the pointer outside the view, the
#     occurrence's cube with its occurrence and its box as placed, every hit
#     near to far along x, and only the selected cube with selection: true
#     (the cube in front neither hit nor hiding it), the selection kept;
#   - ui_bounds of what is shown, of the selection, with isolation;
#   - in a sketch: ui_state's sketch plane, the rotation locked
#     (view_locked) and freed by Lock Rotation; ui_pick, ui_bounds and the
#     camera answer there and with a command panel open;
#   - 1000 ui_camera moves in about a second reach the last pose with no
#     camera update after it, the camera notifications at most one per
#     drawn frame, and the end settles the view (its log line);
#   - the camera resource names a single set as this connection's, and
#     view.fit sends one notification, its cause command;
#   - the camera and query calls leave the design and its undo history as
#     they were.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-navigation-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v xdotool > /dev/null || { echo "xdotool is required"; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
FLOW="$(dirname "$0")/ui-mcp-navigation.py"
WORK=$(mktemp -d /tmp/mitcad-ui-mcp-navigation.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
# The listener's record in a private folder of the test's own.
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery
FILE=$(python3 -I "$FLOW" --make-design "$CLI" "$WORK") || ui_fail "mitcad-cli did not make the design"

ui_start_display
ui_start_app --mcp-folder "$WORK" --open "$FILE"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
ui_expect_log "View area " "the 3D view is laid out"
ui_wait_idle
ui_focus_main
ui_sync
# The 3D view's corners on the screen, for the pointer: the whole view's,
# as its normalized coordinates span it, also where cards lie over its
# corners (ui_view_at would take those in the room the cards leave free,
# mitcad#5991).
read -r _ _ vx vy vw vh <<< "$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)"
[ -n "$vh" ] || ui_fail "the app did not log its view area"
VX0=$((X + vx * UI_SCALE))
VY0=$((Y + vy * UI_SCALE))
VX1=$((X + (vx + vw) * UI_SCALE))
VY1=$((Y + (vy + vh) * UI_SCALE))

echo "--- Scene-aware navigation through the bridge"
ui_mark
python3 -I "$FLOW" "$CLI" "$FILE" "$VX0" "$VY0" "$VX1" "$VY1" || ui_fail "the scene-aware navigation flow failed (above)"
ui_expect_new "MCP camera motion ended (ended by its client): 1000 pose(s), " "the stream's end is logged with its poses"
ui_crashed && ui_fail "the application crashed"
ui_finish "UI live MCP scene-aware navigation test"
