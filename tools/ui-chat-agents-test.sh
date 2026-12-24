#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-chat-test.sh
# check-all sources: app/agent app/mcp/ChatGate.hpp app/mcp/LiveServer.cpp app/mcp/AgentIndicator.cpp app/mcp/AssistantSetup.cpp
# check-all sources: app/mcp/ConnectAssistantDialog.cpp app/framework/FloatingLayout.cpp app/framework/TitleBar.cpp
# check-all sources: app/tests/chat_test_agent.cpp core/mcp/src/chat core/ffi/src/chat.rs tools/cli tools/ui-chat-test.py
# check-all sources: app/MainWindowMcp.cpp app/mcp/AgentFolders.cpp core/mcp/src/catalog.rs
# check-all sources: app/MainWindow.cpp app/framework/TestDriverAssistant.cpp
# check-all sources: app/MainWindowComments.cpp app/MainWindowImageReferences.cpp
# The chat panel's second half (tools/ui-chat-test.py --parts=agents): the
# Docked layout, connected assistants, account failures, the Anthropic API,
# a local model and the Agent Client Protocol; a test of its own twice a day
# (mitcad#6063, tools/test-categories.tsv).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-chat-agents-test.sh
CHAT_PARTS=agents
# shellcheck source=tools/ui-chat-test.sh
source "$(dirname "$0")/ui-chat-test.sh"
