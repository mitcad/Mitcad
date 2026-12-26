#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/BrowserController.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/timeline_entries.rs tools/cli
# When components were made and copied, in the Timeline (mitcad#6671,
# GitHub mitcad/Mitcad#1791) on macOS, through the test driver: the shared
# steps tools/ui-scripts/timeline-entries.mitcad-ui in the Floating layout
# and, on the design they save, timeline-entries-reopen.mitcad-ui in the
# Docked one (the Linux and Windows tests' scripts).
# Usage: tools/ui-macos-timeline-entries-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-timeline-entries}"
UI_TIMEOUT=200
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/timeline-entries.mitcad
"$2" run "$here/ui-scripts/timeline-entries.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/timeline-entries.mitcad-ui \
  ui_run_app timeline-entries --ui=qt --chrome=floating --no-recovery --no-mcp --open "$design"
ui_expect_log 'TestDriver: done' 'a feature made between two pastes, in the strip and the History list'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/timeline-entries-reopen.mitcad-ui \
  ui_run_app timeline-entries-reopen --ui=qt --chrome=docked --no-recovery --no-mcp --open "$design"
ui_expect_log 'TestDriver: done' 'the saved design has it there, a picked copy marks its own Paste'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt timeline-entries'
