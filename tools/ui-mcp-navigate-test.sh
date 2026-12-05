#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcpNavigate.cpp app/MainWindowMcpNavigation.cpp app/MainWindowMcp.cpp app/mcp
# check-all sources: app/view/SpaceMouseController.cpp app/view/SpaceMouseView.cpp app/view/CameraMotionView.cpp
# check-all sources: app/OcctViewer.cpp core/mcp core/ffi/src/mcp.rs tools/cli tools/ui-mcp-navigate.py
# check-all sources: tools/ui-mcp-live.py
# Live MCP's ui_navigate (mitcad#3226, follow-up of mitcad#3224) through
# the real UI on Xvfb and the actual bridge, `mitcad-cli mcp --connect`: the
# flow of tools/ui-mcp-navigate.py on a design with a 20 mm cube and a
# sketch:
#   - a stream of ui_navigate calls turns the view; once the calls stop the
#     view settles by itself after 100 ms, and the camera resource names the
#     motion as this connection's;
#   - all axes zero stop the view at once; a ui_camera set ends the motion;
#   - in the sketch the rotation is locked as for a 3D mouse (a turn holds
#     still, a pan moves);
#   - the design and its undo history stay as they were.
# Here: the log says why each navigation ended (no input for 100 ms, all
# axes zero, the camera set) and that it ended as a 3D mouse's motion ends.
# The controller's rules (the settings, the locks, the timeout, the device
# taking over) are the app.unit test space_mouse_navigate's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-navigate-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
FLOW="$(dirname "$0")/ui-mcp-navigate.py"
WORK=$(mktemp -d /tmp/mitcad-ui-mcp-navigate.XXXXXX)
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

echo "--- ui_navigate through the bridge"
ui_mark
python3 -I "$FLOW" "$CLI" "$FILE" || ui_fail "the ui_navigate flow failed (above)"
ui_expect_new "Navigation input ended: no input for 100 ms" "the navigation stopped when the calls stopped"
ui_expect_new "Navigation input ended: all axes zero" "all axes zero stopped the navigation"
ui_expect_new "Navigation input ended: the camera was set" "a ui_camera set ended the navigation"
ui_expect_new "3D mouse motion: " "the navigation ended as a 3D mouse's motion ends"
ui_crashed && ui_fail "the application crashed"
ui_finish "UI live MCP ui_navigate test"
