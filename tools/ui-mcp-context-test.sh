#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcpUi.cpp app/mcp/LiveServer.cpp app/framework/Ribbon.cpp
# check-all sources: core/mcp/src/ui_context.rs core/mcp/src/lib.rs core/ffi/src/mcp.rs tools/cli
# check-all sources: tools/ui-mcp-context.py tools/ui-mcp-live.py
# The working context for controllers over live MCP (mitcad#4989) through
# the real UI on Xvfb and the actual bridge, `mitcad-cli mcp --connect`:
# the flow of tools/ui-mcp-context.py, Floating and Docked: the resource
# mitcad://ui-context subscribed and read, no update for the same context,
# none for a connection without the token, Solid and Assembly, a sketch
# opened, a command panel in it, Finish Sketch and Cancel Sketch back on the
# tab shown before, a 3D sketch, unsubscribing, another design, the first
# one replaced, and a reconnected bridge.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-context-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
FLOW="$(dirname "$0")/ui-mcp-context.py"
WORK=$(mktemp -d /tmp/mitcad-ui-mcp-context.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

ui_start_display

context_flow() {
  local name=$1 chrome=$2 files design
  echo "--- The working context over live MCP, $name"
  files=$WORK/$chrome
  mkdir -p "$files"
  # The listener's record in a private folder of this run's own.
  export MITCAD_MCP_DISCOVERY_DIR=$files/discovery
  design=$(python3 -I "$FLOW" --make-design "$CLI" "$files") || ui_fail "$name: mitcad-cli did not make the design"
  ui_start_app --chrome="$chrome" --mcp-folder "$files" --open "$design"
  ui_expect_log "MCP live instance:" "$name: the application's MCP listener is up"
  ui_expect_log "View area " "$name: the 3D view is laid out"
  ui_wait_idle
  ui_focus_main
  ui_sync
  python3 -I "$FLOW" "$CLI" "$design" || ui_fail "$name: the working context flow failed (above)"
  ui_crashed && ui_fail "$name: the application crashed"
  ui_stop_app
}

context_flow Floating floating
if ui_layout_part docked; then
  context_flow Docked docked
fi
ui_finish "UI live MCP working context test"
