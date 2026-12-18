#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/mcp/ChatGate.hpp app/mcp/LiveServer.cpp app/tests/chat_test_agent.cpp
# check-all sources: core/mcp/src/chat core/ffi/src/chat.rs tools/cli tools/ui-chat-test.py tools/ui-chat-hangul-test.py
# check-all sources: app/framework/TestDriverAssistant.cpp app/translations/mitcad_ko.ts
# Korean in the chat panel (mitcad#4011) on a hidden Xvfb display:
# tools/ui-chat-hangul-test.py runs the application in the Korean interface
# with the scripted test agent (app/tests/chat_test_agent.cpp) in place of
# Claude Code, Codex and a custom command, and a scripted model service of
# its own in place of the Anthropic API and a local model's server: Korean
# messages, typed and composed through the input method, reach each agent
# byte for byte, and their streamed Hangul answers (each line split inside a
# character's bytes) show byte for byte with a glyph for every character;
# the undo step named after the message, the approval card of a save into
# a Hangul folder and file, the reopened design's history and a replaced
# session's handoff keep them. Windows runs the same script as
# app.ui-windows-chat-hangul, macOS as app.ui-macos-chat-hangul
# (cmake/ui-tests/).
#
# The glyph check needs a font with Hangul (fonts-noto-cjk); without one it
# is left out with a note, the byte checks run.
#
# Usage: tools/ui-chat-hangul-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CHAT_AGENT=${UI_CHAT_AGENT:-$(dirname "$UI_APP")/test_chat_agent}
[ -x "$CHAT_AGENT" ] || ui_fail "the chat's test agent is missing: build the test_chat_agent target"
ui_start_display
export LIBGL_ALWAYS_SOFTWARE=1
CHAT_LOG_DIR=${MITCAD_UI_LOG_DIR:-$UI_DATA}/chat-hangul
python3 -I "$(dirname "$0")/ui-chat-hangul-test.py" "$UI_APP" "$CHAT_AGENT" "$CHAT_LOG_DIR" ||
  ui_fail "Korean in the chat panel failed; see $CHAT_LOG_DIR"
ui_finish "UI chat Korean round trip test"
