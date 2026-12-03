#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/agent/ChatController.cpp app/agent/MainWindowChat.cpp app/MainWindowMcp.cpp
# check-all sources: app/framework/TestDriverAssistant.cpp tools/ui-scripts/feedback-refine.mitcad-ui
# Refine with AI in Help › Send Feedback (mitcad#2626) on Xvfb, by the
# shared steps tools/ui-scripts/feedback-refine.mitcad-ui (the Windows
# counterpart is tools/ui-windows-feedback-refine-test.ps1, the macOS one
# tools/ui-macos-feedback-refine-test.sh): no chat agent, so no Refine with
# AI; the form does not block the window (a second Send Feedback brings it
# to the front); live MCP's feedback_refine fills the form's summary and
# description (What, Why, How it would be used, Existing features, the
# user's own text kept) and its note shows; the kind Bug is refused;
# an edit takes the note away; the preview holds the filled text and
# "Pre-triaged by an AI agent"; nothing is sent.
#
# HOME is the test's own: no chat agent's sign-in is found.
# Usage: tools/ui-feedback-refine-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-feedback-refine.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"

export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/feedback-refine.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
grep -q '^Open URL' "$UI_LOG" && ui_fail "something was sent: $(grep '^Open URL' "$UI_LOG" | head -1)"
echo "ok   nothing was sent"

ui_finish "UI Refine with AI in Send Feedback test"
