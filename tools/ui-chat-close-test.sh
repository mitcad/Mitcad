#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/tests/chat_test_agent.cpp app/framework/ShutdownSteps.cpp
# check-all sources: tools/ui-chat-test.py tools/ui-chat-close-test.py tools/ui-scripts/panel-message-top.json
# A window closed with an idle chat (mitcad#6469) on a hidden Xvfb display:
# tools/ui-chat-close-test.py runs the application with the scripted test
# agent (app/tests/chat_test_agent.cpp) in place of Claude Code and of a
# custom command: closed with its tab while MitCad runs on, and closed as
# MitCad quits, the agent's program ends by itself and is not killed with
# its window. (Codex: the run "full" of tools/ui-chat-agents-test.sh.)
#
# Usage: tools/ui-chat-close-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CHAT_AGENT=${UI_CHAT_AGENT:-$(dirname "$UI_APP")/test_chat_agent}
[ -x "$CHAT_AGENT" ] || ui_fail "the chat's test agent is missing: build the test_chat_agent target"
ui_start_display
export LIBGL_ALWAYS_SOFTWARE=1
CHAT_LOG_DIR=${MITCAD_UI_LOG_DIR:-$UI_DATA}/chat-close
python3 -I "$(dirname "$0")/ui-chat-close-test.py" "$UI_APP" "$CHAT_AGENT" "$CHAT_LOG_DIR" ||
  ui_fail "closing a window with an idle chat failed; see $CHAT_LOG_DIR"
ui_finish "UI closing a window with an idle chat"
