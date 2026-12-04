#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/agent/ChatController.cpp app/agent/MainWindowChat.cpp app/MainWindowMcp.cpp
# check-all sources: app/framework/TestDriverAssistant.cpp tools/ui-scripts/feedback-refine.mitcad-ui
# Refine with AI in Help › Send Feedback (mitcad#2626) on macOS, in the Qt
# frontend, as tools/ui-feedback-refine-test.sh on Linux, by the shared
# steps tools/ui-scripts/feedback-refine.mitcad-ui: no chat agent, so no
# Refine with AI; the form does not block the window; live MCP's
# feedback_refine fills the form and its note shows; the kind Bug is
# refused; an edit takes the note away; the preview holds the filled text
# and "Pre-triaged by an AI agent"; nothing is sent.
# Usage: tools/ui-macos-feedback-refine-test.sh <app> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <app> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${2:-ui-macos-feedback-refine}"
UI_TIMEOUT=240

MITCAD_TEST_STEP_MS=70 MITCAD_TEST_LOG_URLS=1 \
  MITCAD_TEST_INPUT=$here/ui-scripts/feedback-refine.mitcad-ui \
  ui_run_app feedback-refine --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
# The address MITCAD_TEST_LOG_URLS logs instead of opening it; literal
# text, as ui_expect_no_log reads it (the driver's own trace of the
# script's expect-no-log '^Open URL' holds "^Open URL").
ui_expect_no_log 'Open URL (test, not opened)' 'nothing was sent'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt Refine with AI in Send Feedback"
