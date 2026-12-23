#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_blocks.rs core/model-api/src/drafting_line.rs core/model-api/src/drafting_view.rs core/drafting/src/blocks core/drafting/src/blocks.rs core/drafting/src/command core/drafting/src/render.rs
# check-all sources: tools/ui-scripts/drafting-blocks.mitcad-ui tools/ui-scripts/drafting-blocks.json
# check-all sources: tools/ui-scripts/drafting-blocks-library.json core/drafting/src/xref.rs core/model/src/file/mod.rs
# 2D drafting blocks in a drawing's model space (mitcad#4747): the shared
# input script tools/ui-scripts/drafting-blocks.mitcad-ui of
# tools/ui-drafting-blocks-test.sh in the Qt frontend: a block with an
# attribute defined, inserted, its value edited, and the block edited in
# place; Insert Block's chooser and its From File… on a second design
# (mitcad#5810).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-blocks-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-blocks.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
"$cli" run "$here/ui-scripts/drafting-blocks-library.json" --save "$MITCAD_TEST_WORK/library.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-blocks.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-blocks --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Block in the model space of Drawing1"' 'the block was defined'
ui_expect_log '"undo":"Insert in the model space of Drawing1"' 'the block was inserted'
ui_expect_log '"undo":"Edit Attributes in the model space of Drawing1"' "the reference's value was edited"
ui_expect_log '"undo":"Close Block in the model space of Drawing1"' 'the block edited in place was saved'
ui_expect_log 'Insert Block chosen: Door from the drawing' "the chooser gave the drawing's block"
ui_expect_log 'Insert Block chosen: A from library[.]mitcad' "the chooser gave the design's block"
ui_expect_log '^TestDriver: done' 'the drawing took the blocks'
ui_expect_no_log 'TestDriver: FAIL' 'no failed blocks assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting blocks'
