#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/mcp/ChatGate.hpp app/mcp/LiveServer.cpp app/mcp/AgentIndicator.cpp app/mcp/AssistantSetup.cpp
# check-all sources: app/mcp/ConnectAssistantDialog.cpp app/framework/FloatingLayout.cpp app/framework/TitleBar.cpp
# check-all sources: app/tests/chat_test_agent.cpp core/mcp/src/chat core/ffi/src/chat.rs tools/cli tools/ui-chat-test.py
# check-all sources: app/MainWindowMcp.cpp app/mcp/AgentFolders.cpp core/mcp/src/catalog.rs
# check-all sources: app/MainWindow.cpp app/framework/TestDriverAssistant.cpp
# check-all sources: app/MainWindowComments.cpp app/MainWindowImageReferences.cpp
# The chat panel (mitcad#947) on a hidden Xvfb display: tools/ui-chat-test.py
# runs the application with the scripted test agent (app/tests/
# chat_test_agent.cpp) in place of Claude Code and Codex, through the real
# live MCP server and mitcad-cli bridge: setup (not installed, installed
# meanwhile, sign-in), the privacy notice, one undo step per message, the
# approval cards, a user's change during a turn, Stop, the tool calls'
# group rows, the history of a
# reopened design and its resumed session, Claude
# Desktop only, an attached picture added to the
# design as a comment's image and as an image reference from its
# thumbnail's menu (mitcad#3438), and Codex through its app server chosen
# in the agent switcher (kept as the last used one); a design made
# from the open one with document_new and built in (mitcad#1266).
#
# The other half is a test of its own, tools/ui-chat-agents-test.sh, twice a
# day (mitcad#6063; it runs this script with CHAT_PARTS=agents): the Docked
# layout with the model choice, Claude Desktop connected while the chat's
# shared sign-in fails (mitcad#1297), MitCad's listener full (mitcad#5208),
# each agent's account failure (mitcad#1126); the API endpoints and
# local models (phase 2) against a scripted service of the script's own on
# localhost: the Anthropic API with its key typed in the panel, its
# conversation resumed, and a local model's server found once it answers;
# a custom command over the Agent Client Protocol (mitcad#1198): one that
# does not answer the handshake, then the scripted agent's.
# Windows runs the halves of the same script as app.ui-windows-chat and
# app.ui-windows-chat-agents, macOS as app.ui-macos-chat and
# app.ui-macos-chat-agents (cmake/ui-tests/shared/ui-chat.cmake).
#
# Usage: tools/ui-chat-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CHAT_AGENT=${UI_CHAT_AGENT:-$(dirname "$UI_APP")/test_chat_agent}
[ -x "$CHAT_AGENT" ] || ui_fail "the chat's test agent is missing: build the test_chat_agent target"
ui_start_display
export LIBGL_ALWAYS_SOFTWARE=1
CHAT_PARTS=${CHAT_PARTS:-panel}
CHAT_LOG_DIR=${MITCAD_UI_LOG_DIR:-$UI_DATA}/chat
[ "$CHAT_PARTS" = panel ] || CHAT_LOG_DIR=$CHAT_LOG_DIR-$CHAT_PARTS
python3 -I "$(dirname "$0")/ui-chat-test.py" "--parts=$CHAT_PARTS" "$UI_APP" "$CHAT_AGENT" "$CHAT_LOG_DIR" ||
  ui_fail "the chat panel failed; see $CHAT_LOG_DIR"
ui_finish "UI chat panel test ($CHAT_PARTS)"
