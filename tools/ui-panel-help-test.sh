#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowPanelHelp.cpp app/commands/GuideSections.cpp app/framework/UserGuide.hpp
# check-all sources: app/framework/CommandPanelHeader.cpp app/framework/CommandPanel.cpp app/MainWindow.cpp
# check-all sources: app/report/ReportCenter.cpp app/framework/TestDriver.cpp tools/ui-scripts/panel-help.mitcad-ui
# A command panel's Help button (mitcad#4943, GitHub mitcad/Mitcad#1648)
# through the real UI, Docked and Floating: the in-process test driver
# (tools/ui-scripts/panel-help.mitcad-ui) opens Router Edge's panel on the
# demo block and clicks Help in its title row, which would open the User
# Guide on GitHub at Router Edge's section (#router-edge); Box's panel,
# whose command the guide has no section of its own for, opens the guide's
# start. No browser opens: MITCAD_TEST_LOG_URLS=1 (ui-test-lib.sh) logs
# the address instead. The Windows counterpart is
# tools/ui-windows-panel-help-test.ps1, the macOS one
# tools/ui-macos-panel-help-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-panel-help-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

SCRIPT=$(cd "$(dirname "$0")" && pwd)/ui-scripts/panel-help.mitcad-ui
GUIDE='https://github\.com/mitcad/Mitcad/blob/(main|v[0-9]+\.[0-9]+\.[0-9]+)/docs/user-guide\.md'
# A section is in its chapter's file, docs/user-guide/<chapter>.md (mitcad#5699).
SECTION='https://github\.com/mitcad/Mitcad/blob/(main|v[0-9]+\.[0-9]+\.[0-9]+)/docs/user-guide/[a-z0-9-]+\.md#router-edge'

ui_start_display

for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  echo "--- Command panel Help, $chrome"
  MITCAD_TEST_INPUT=$SCRIPT ui_start_app --demo --chrome=$chrome
  for _ in $(seq 1 450); do
    grep -q '^TestDriver: \(done\|FAIL\)' "$UI_LOG" && break
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  grep -q '^TestDriver: done' "$UI_LOG" ||
    ui_fail "the test script failed ($chrome): $(grep -m1 'TestDriver: FAIL' "$UI_LOG")"
  section=$(grep -cE "Open URL \(test, not opened\): $SECTION\$" "$UI_LOG")
  [ "$section" = 1 ] || ui_fail "$chrome: Router Edge's section logged $section times, not once"
  start=$(grep -cE "Open URL \(test, not opened\): $GUIDE\$" "$UI_LOG")
  [ "$start" = 1 ] || ui_fail "$chrome: the guide's start logged $start times, not once"
  echo "ok   $chrome: Router Edge's Help opened $(grep -oE "$SECTION" "$UI_LOG" | tail -1)"
  echo "ok   $chrome: Box's Help opened the guide's start"
  ui_stop_app
done

ui_finish "command panel help"
