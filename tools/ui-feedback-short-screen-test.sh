#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/framework/FitToScreen.cpp app/framework/FitToScreen.hpp
# check-all sources: app/framework/TestDriverWindowFit.cpp tools/ui-scripts/feedback-short-screen.mitcad-ui
# Send Feedback on a screen lower than its form (mitcad#3968), on a private
# Xvfb display 600 logical pixels high: with the screenshot's crop view
# shown, from the window (Help › Send Feedback, Screenshot on) and from a
# region (F9), the form stays within the screen's available area, its body
# scrolls and Preview… and Cancel stay whole below it; Preview… opens
# Review Report with the screenshot; in the Floating and the Docked layout
# (tools/ui-scripts/feedback-short-screen.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-feedback-short-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
UI_SCREEN_HEIGHT=600
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  MITCAD_TEST_INPUT=$here/ui-scripts/feedback-short-screen.mitcad-ui \
    ui_start_app --ui=qt --no-mcp --chrome=$chrome
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the short screen script ($chrome) timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'Send Feedback: the form scrolls to fit the screen' "the form scrolls on the low screen ($chrome)"
  ui_expect_log 'Report section screenshot: ' "Review Report has the screenshot ($chrome)"
  ui_expect_log 'TestDriver: done' "Send Feedback within the low screen, from the window and a region ($chrome)"
done
ui_finish 'UI feedback short screen'
