#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/select_cmds.rs core/drafting/src/command/line.rs
# check-all sources: tools/ui-scripts/drafting-quick-select.mitcad-ui tools/ui-scripts/drafting-quick-select.json
# 2D drafting Quick Select and Select Similar (mitcad#5216): the shared
# input script tools/ui-scripts/drafting-quick-select.mitcad-ui of
# tools/ui-drafting-quick-select-test.sh in the Qt frontend: Quick Select
# of the circles on one layer, Select Similar from one block reference,
# Erase taking them each time.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-quick-select-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-quick-select.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-quick-select.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-quick-select --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing opened: D1 Drawing1' 'the drawing opened'
ui_expect_log 'Quick Select found 2 entities' 'the circles on one layer selected'
ui_expect_log 'Select Similar found 2 entities' 'the references of one block selected'
ui_expect_log '"undo":"Erase in the model space of Drawing1"' 'what was found erased'
ui_expect_log '^TestDriver: done' 'the other circle and block reference kept'
ui_expect_no_log 'TestDriver: FAIL' 'no failed quick select assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting Quick Select and Select Similar'
