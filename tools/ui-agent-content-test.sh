#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/mcp/LogRing.cpp app/mcp/UiCommandList.cpp app/mcp/LiveServer.cpp app/MainWindowMcpUi.cpp
# check-all sources: app/MainWindowMcpInput.cpp app/MainWindowComments.cpp app/view/CommentsWindow.cpp app/view/CommentImages.cpp
# check-all sources: app/framework/MessageBand.cpp app/tests/chat_test_agent.cpp core/mcp/src/agent_content.rs core/ffi/src/agent_content.rs
# check-all sources: app/mcp/DialogWatch.cpp app/mcp/ModalGuard.cpp
# check-all sources: app/view/CommentPinOverlay.cpp app/view/ViewToolTip.cpp
# check-all sources: app/framework/TypedTextLog.cpp app/framework/CommandSessionScript.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/NoteRow.cpp app/framework/Dialogs.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/WrappingButtonBox.cpp app/framework/ShortcutBindings.hpp app/MainWindowMcp.cpp
# check-all sources: tools/ui-agent-content-test.py tools/ui-chat-test.py tools/ui-mcp-live.py
# AI assistant content (mitcad#5776, mitcad#6100, mitcad#6266) on a hidden Xvfb display:
# tools/ui-agent-content-test.py runs the application once with an assistant
# connected through the real bridge and the chat's scripted test agent
# (app/tests/chat_test_agent.cpp): the notice with its counts, Ignore, the
# review with images, an item checked and then changed, which is shown before
# it is approved, a changed text beside the approved one, revoking, the
# tooltips of a comment's pin and row, which no picture of the assistant's has,
# Share with AI assistants, the chat's Instructions view, a comment revoked
# while a message is queued, and everything an assistant tries meanwhile,
# with ui_dialog's read of the open Reply, Edit and image windows (mitcad#6272)
# and what it gets of Add Comment's panel, of Capture and Annotate and of
# Save Image As while the user writes in them (mitcad#6274), and Add Comment's
# OK and Share with AI, which only the user's own click presses, and not just after
# the assistant changed the panel (mitcad#7113).
#
# Usage: tools/ui-agent-content-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CHAT_AGENT=${UI_CHAT_AGENT:-$(dirname "$UI_APP")/test_chat_agent}
[ -x "$CHAT_AGENT" ] || ui_fail "the chat's test agent is missing: build the test_chat_agent target"
ui_start_display
export LIBGL_ALWAYS_SOFTWARE=1
CONTENT_LOG_DIR=${MITCAD_UI_LOG_DIR:-$UI_DATA}/agent-content
python3 -I "$(dirname "$0")/ui-agent-content-test.py" "$UI_APP" "$CHAT_AGENT" "$CONTENT_LOG_DIR" ||
  ui_fail "AI assistant content failed; see $CONTENT_LOG_DIR"
ui_finish "UI AI assistant content test"
