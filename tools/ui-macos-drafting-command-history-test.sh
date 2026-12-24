#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/variables.rs core/drafting/src/matching.rs
# check-all sources: tools/ui-scripts/drafting-command-history.mitcad-ui tools/ui-scripts/drafting-command-history.json
# The drafting command line's input history, U typed, a variable typed and
# Match Properties (mitcad#5228), and the command history shown and copied
# (mitcad#5239): the shared input script
# tools/ui-scripts/drafting-command-history.mitcad-ui of
# tools/ui-drafting-command-history-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-command-history-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-command-history.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-command-history.mitcad-ui \
  ui_run_app drafting-command-history --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Variable in the paper space of Sheet1 of Drawing1"' 'LTSCALE typed was one undo step'
ui_expect_log '^Drafting input recalled: c$' 'Up recalled C'
ui_expect_log '^Undo: Circle in the paper space of Sheet1 of Drawing1$' "U undid the circle through the window's Undo"
ui_expect_log '^TestDriver: model text entity[.]layer = 8$' 'MA copied the layer (Walls, by its handle)'
ui_expect_log '^Drafting command history opened by button: ' 'the button opened the command history'
ui_expect_log '^Drafting command history closed by F2$' 'F2 closed the command history'
ui_expect_log '^TestDriver: done' 'the command line took the variable, the circle, Up, U and MA, and showed its history'
ui_expect_no_log 'TestDriver: FAIL' 'no failed command line assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting command history'
