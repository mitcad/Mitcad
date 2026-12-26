#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_clip.rs core/drafting/src/command core/drafting/src/clipboard.rs core/drafting/src/inquiry.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-clipboard.mitcad-ui tools/ui-scripts/drafting-clipboard.json
# Measure and the clipboard of 2D drafting (mitcad#4750): the shared input
# script tools/ui-scripts/drafting-clipboard.mitcad-ui of
# tools/ui-drafting-clipboard-test.sh in the Qt frontend: Distance's
# report, CopyBase of a line picked on Drawing1's sheet, PasteClip into
# Drawing2.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-clipboard-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-clipboard.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-clipboard.mitcad-ui \
  ui_run_app drafting-clipboard --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Panel Drafting result values: Distance = 100[.]0000' "Distance's report shown over the command line"
ui_expect_log '^Drafting clip copied: 1 entities$' 'CopyBase copied the line picked on the sheet'
ui_expect_log '"undo":"PasteClip in the paper space of Sheet1 of Drawing2"' 'PasteClip pasted into Drawing2 as one undo step'
ui_expect_log '^TestDriver: model text entity[.]end = \[150,50\]$' 'the line pasted at the typed point'
ui_expect_log '^TestDriver: done' 'measured, copied from one drawing and pasted into another'
ui_expect_no_log 'TestDriver: FAIL' 'no failed clipboard assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting clipboard'
