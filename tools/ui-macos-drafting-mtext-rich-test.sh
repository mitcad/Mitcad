#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_mtext.rs core/model-api/src/drafting_layers.rs core/drafting/src/text core/drafting/src/command
# check-all sources: core/drafting/src/render core/drafting/src/properties.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-mtext-rich.mitcad-ui tools/ui-scripts/drafting-mtext-rich.json
# Rich multiline texts of 2D drafting (mitcad#5222): the shared input script
# tools/ui-scripts/drafting-mtext-rich.mitcad-ui of
# tools/ui-drafting-mtext-rich-test.sh in the Qt frontend: Multiline Text in
# two columns with a numbered list and a stacked fraction, edited shown
# formatted, and a masked text hiding the line under it.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-mtext-rich-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-mtext-rich.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-mtext-rich.mitcad-ui \
  ui_run_app drafting-mtext-rich --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting text editor gave 4 lines' 'the editor gave the list, the stack and the last line'
ui_expect_log '^Drafting text double-clicked: MTEXT' 'a double-click started Edit Text'
ui_expect_log '^TestDriver: done' 'a text in columns typed and edited formatted, a masked text over a line'
ui_expect_no_log 'TestDriver: FAIL' 'no failed text assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting rich text'
