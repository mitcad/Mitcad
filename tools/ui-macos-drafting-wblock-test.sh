#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Dialogs.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/drafting/src/command core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-wblock.mitcad-ui tools/ui-scripts/drafting-wblock.json
# Write Block of 2D drafting (mitcad#5223): the shared input script
# tools/ui-scripts/drafting-wblock.mitcad-ui of
# tools/ui-drafting-wblock-test.sh in the Qt frontend: the Drawing tab's
# Write Block… runs the command line's steps, a line written as objects
# with Convert to block, the file chosen in the save dialog, and the file
# inserted into another drawing.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-wblock-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
# The regression pass and full suite may share the same output directory.
MITCAD_TEST_WORK=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 2
export MITCAD_TEST_WORK
"$cli" run "$here/ui-scripts/drafting-wblock.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-wblock.mitcad-ui \
  ui_run_app drafting-wblock --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Write Block started from the Drawing tab: D1$' "the Drawing tab's entry started the command"
ui_expect_log '^Drafting input goes on: the model is idle$' 'an answer given while a job holds the model waits for it (mitcad#6114)'
ui_expect_log 'Wrote piece[.]dxf, and the objects are now the block piece' 'the objects were written and converted to a block'
ui_expect_log '^TestDriver model command: drafting_bind_xref' 'the written file was inserted into another drawing'
ui_expect_log '^TestDriver: done' 'the inserted block holds the objects'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Write Block assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting Write Block'
