#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/mcp/LiveServer.cpp app/mcp/EndpointLimits.cpp app/mcp/LocalEndpoint.cpp
# check-all sources: app/mcp/AgentIndicator.cpp app/mcp/ConnectAssistantDialog.cpp tools/cli
# check-all sources: tools/ui-mcp-idle-release.py tools/ui-mcp-live.py
# More assistants than MitCad's 8 places (mitcad#6605), through the real UI
# on Xvfb and the actual bridge, `mitcad-cli mcp --connect`: the flow of
# tools/ui-mcp-idle-release.py. Eight idle assistants connected, a ninth gets
# in and the one unused the longest is let go; while it is, the assistant
# indicator's menu says that it connects again by itself, and Connect AI
# Assistant gives no advice to reconnect it. Its next call connects it. With
# eight assistants at work a ninth is refused in words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-idle-release-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-mcp-idle-release.XXXXXX)
FLOW=""
trap '[ -n "$FLOW" ] && kill "$FLOW" 2> /dev/null; ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery

ui_start_display
ui_start_app --mcp-folder "$WORK"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
ui_expect_log "Agent indicator: no agent" "the agent indicator says the window accepts agents"

ui_mark
python3 -I "$(dirname "$0")/ui-mcp-idle-release.py" "$CLI" "$WORK" &
FLOW=$!
for _ in $(seq 1 600); do
  [ -e "$WORK/released" ] && break
  kill -0 "$FLOW" 2> /dev/null || ui_fail "the flow ended early (above)"
  sleep 0.1
done
[ -e "$WORK/released" ] || ui_fail "no assistant was let go"
ui_expect_new "MCP: claude-code was idle and gave its place to a new client" "the window let the idle assistant go"

echo "--- What the window says of the assistant it let go"
ui_focus_main
ui_mark
ui_step "the indicator's menu (right click)" ui_click_logged "Agent indicator" 3
ui_expect_new "✓ Claude Code — idle, connects again by itself" "its row: not blocked, and nothing to do"
ui_step "close the menu (Esc)" ui_key Escape
ui_focus_main
ui_mark
ui_step "Connect AI Assistant" ui_command "Connect AI Assistant"
ui_expect_new "Connect AI Assistant choice Claude Code at" "the dialog is laid out"
ui_focus_dialog '^Connect AI Assistant$'
# A dialog just shown is laid out again: the click goes to the place that
# stays the same over a sync and a short wait.
for _ in $(seq 1 20); do
  before=$(grep -F "Connect AI Assistant choice Claude Code at " "$UI_LOG" | tail -1)
  ui_sync
  sleep 0.3
  [ "$before" = "$(grep -F "Connect AI Assistant choice Claude Code at " "$UI_LOG" | tail -1)" ] && break
done
ui_step "Claude Code" ui_click_logged "Connect AI Assistant choice Claude Code"
ui_expect_new "Connect AI Assistant: Claude Code, released: Claude Code is idle and connects again by itself when it uses MitCad" \
  "the dialog gives no advice to reconnect it"
ui_step "close Connect AI Assistant (Esc)" ui_key Escape
ui_focus_main

touch "$WORK/go"
wait "$FLOW" || { FLOW=""; ui_fail "the flow failed (above)"; }
FLOW=""
ui_crashed && ui_fail "the application crashed"
ui_stop_app
ui_finish "UI idle assistants give way test"
