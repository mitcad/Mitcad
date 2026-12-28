#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/CMakeLists.txt app/report/ReportCenter.cpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/user-guide.mitcad-ui
# check-all sources: app/files/StartPage.cpp app/files/StartResources.cpp app/MainWindowStart.cpp
# check-all sources: app/framework/UserGuide.hpp tools/ui-scripts/user-guide-ko.mitcad-ui
# The User Guide (mitcad#1032) through the real UI, from every place that
# opens its start (mitcad#6129: reported from the Start page): the
# in-process test driver clicks User Guide in the Start page's Resources,
# chooses the entry in the menu bar's Help menu and runs the command by the
# command search's id; each time the app would open the guide on GitHub, at
# the release's tag or main. Two starts:
#   - Floating in English (tools/ui-scripts/user-guide.mitcad-ui):
#     docs/user-guide.md;
#   - Docked in Korean (tools/ui-scripts/user-guide-ko.mitcad-ui), a
#     language the guide is translated to: docs/user-guide.ko.md.
# No browser opens: MITCAD_TEST_LOG_URLS=1 (ui-test-lib.sh) logs the
# address instead. The ctest repo.guide-size keeps the guide's files small
# enough for GitHub to show.
# The Windows counterpart is tools/ui-windows-user-guide-test.ps1.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-user-guide-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

SCRIPTS=$(cd "$(dirname "$0")" && pwd)/ui-scripts
ADDRESS='https://github\.com/mitcad/Mitcad/blob/(main|v[0-9]+\.[0-9]+\.[0-9]+)/docs'
# The Start tab at launch.
export MITCAD_START_PAGE=1

ui_start_display

# guide_run chrome language script file: each of the run's three ways to
# the guide logged the address of docs/<file>, and nothing else was opened.
guide_run() {
  local chrome=$1 language=$2 script=$3 file=$4 guide opened all
  guide="$ADDRESS/${file//./\\.}\$"
  echo "--- User Guide, $chrome, $language"
  MITCAD_TEST_INPUT=$SCRIPTS/$script ui_start_app --chrome="$chrome" --language="$language"
  for _ in $(seq 1 300); do
    grep -q '^TestDriver: \(done\|FAIL\)' "$UI_LOG" && break
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  grep -q '^TestDriver: done' "$UI_LOG" ||
    ui_fail "the test script failed ($chrome, $language): $(grep -m1 'TestDriver: FAIL' "$UI_LOG")"
  opened=$(grep -cE "Open URL \(test, not opened\): $guide" "$UI_LOG")
  all=$(grep -cE 'Open URL \(test, not opened\): ' "$UI_LOG")
  [ "$opened" = 3 ] && [ "$all" = 3 ] ||
    ui_fail "$chrome, $language: $opened of $all opened addresses are the guide's, not 3 of 3"
  echo "ok   $chrome, $language: the Start page, Help > User Guide and the command opened $(grep -oE "$guide" "$UI_LOG" | tail -1)"
  ui_stop_app
}

guide_run floating en user-guide.mitcad-ui user-guide.md
if ui_layout_part docked; then
  guide_run docked ko user-guide-ko.mitcad-ui user-guide.ko.md
fi

ui_finish "user guide"
