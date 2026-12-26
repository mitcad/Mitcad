#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_text.rs core/drafting/src/text core/drafting/src/command core/drafting/src/render
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing tools/ui-scripts/drafting-text.mitcad-ui tools/ui-scripts/drafting-text.json
# Texts, multileaders and text styles of 2D drafting (mitcad#4744): the
# shared input script tools/ui-scripts/drafting-text.mitcad-ui of
# tools/ui-drafting-text-test.sh in the Qt frontend: Text, Text Style,
# Multiline Text and Multileader in the in-place editor, and Edit Text by a
# double-click.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-text-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-text.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-text.mitcad-ui \
  ui_run_app drafting-text --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting text editor gave 2 lines' 'the editor gave two lines'
ui_expect_log '^Drafting text double-clicked: MTEXT' 'a double-click started Edit Text'
ui_expect_log '^TestDriver: done' 'a text written, a style made current, texts given in place and edited'
ui_expect_no_log 'TestDriver: FAIL' 'no failed text assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting text'
