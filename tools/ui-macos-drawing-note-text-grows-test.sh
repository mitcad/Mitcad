#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/AnnotationDialogs.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-note-text-grows.mitcad-ui tools/ui-scripts/drawing-note-text-grows.json
# The Note dialog's Text field grows with the dialog (mitcad#3364): the shared input script
# tools/ui-scripts/drawing-note-text-grows.mitcad-ui of
# tools/ui-drawing-note-text-grows-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-note-text-grows-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-note-text-grows.json" --save "$MITCAD_TEST_WORK/note.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drawing-note-text-grows.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drawing-note-text-grows --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/note.mitcad"
ui_expect_log '^TestDriver: done' 'the Note dialog'"'"'s Text field grows with it'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Note dialog assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Note dialog text grows'
