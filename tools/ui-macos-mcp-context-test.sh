#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcpUi.cpp app/mcp/LiveServer.cpp app/framework/Ribbon.cpp
# check-all sources: core/mcp/src/ui_context.rs core/ffi/src/mcp.rs tools/ui-mcp-context.py tools/ui-mcp-live.py
# The working context for controllers over live MCP (mitcad#4989) on macOS,
# as tools/ui-mcp-context-test.sh on Linux: the flow of
# tools/ui-mcp-context.py through the actual bridge in the Qt frontend,
# Floating and Docked (the resource mitcad://ui-context subscribed and
# read, no update for the same context, none for a connection without the
# token, Solid and Assembly, a sketch with a command panel in it, Finish
# Sketch and Cancel Sketch back on the tab shown before, a 3D sketch,
# unsubscribing, another design, the first one replaced, a reconnected
# bridge). The flow runs beside the app; the app's driver quits once the
# flow has touched its file.
# Usage: tools/ui-macos-mcp-context-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-mcp-context-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300

context_flow() {
  local name=$1 chrome=$2 files design finish flow status
  echo "--- The working context over live MCP, $name"
  files=$UI_ROOT/context-$chrome
  mkdir -p "$files"
  finish=$files/finish
  design=$(python3 -I "$here/ui-mcp-context.py" --make-design "$cli" "$files") || {
    ui_fail "$name: mitcad-cli did not make the design"
    return
  }
  printf "expect-ever 'View area'\nexpect-file '%s' 280\nquit\n" "$finish" > "$files/driver.mitcad-ui"
  python3 -I "$here/ui-mcp-context.py" --finish "$finish" "$cli" "$design" > "$UI_OUT/context-$chrome-flow.log" 2>&1 &
  flow=$!
  MITCAD_TEST_INPUT=$files/driver.mitcad-ui ui_run_app "context-$chrome" --ui=qt --no-recovery \
    --chrome="$chrome" --mcp-folder "$files" --open "$design"
  status=0
  wait "$flow" || status=$?
  cat "$UI_OUT/context-$chrome-flow.log"
  [ "$status" = 0 ] || ui_fail "$name: the working context flow failed (above)"
  ui_expect_log 'MCP live instance:' "$name: the application's MCP listener was up"
}

context_flow Floating floating
context_flow Docked docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: the working context over live MCP, Floating and Docked'
