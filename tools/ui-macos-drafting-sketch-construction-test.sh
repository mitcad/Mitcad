#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchClipboard.cpp app/sketch/SketchClipboardData.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_sketch.rs core/drafting/src/sketch_interop.rs core/drafting/src/clipboard.rs core/sketch/src/dxf.rs
# check-all sources: tools/ui-scripts/drafting-sketch-construction.mitcad-ui tools/ui-scripts/drafting-sketch-construction.json
# A sketch's construction geometry through a drawing and back
# (mitcad#5190): the shared input script
# tools/ui-scripts/drafting-sketch-construction.mitcad-ui of
# tools/ui-drafting-sketch-construction-test.sh in the Qt frontend: a
# drawing's copy of a sketch's construction line and center line comes
# back into the sketch as a construction line and a center line.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-sketch-construction-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-sketch-construction.json" --save "$MITCAD_TEST_WORK/construction.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-construction.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-sketch-construction --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/construction.mitcad"
ui_expect_log '^Drafting clip copied: 3 entities$' 'CopyBase copied the two lines and the circle'
ui_expect_log '^Paste preview: 2 construction curve[(]s[)], 0 construction point[(]s[)]$' "the preview shows the sketch's construction geometry as such"
ui_expect_log '3 curve[(]s[)], 5 point[(]s[)], 0 text[(]s[)] of a drawing, 0 left out$' "the sketch's Paste placed the drawing's copy"
ui_expect_log '^Pasted as construction: 1 curve[(]s[)], 1 center line[(]s[)], 0 point[(]s[)]$' 'the construction line and the center line came back as such'
ui_expect_log '^TestDriver: done' "a sketch's construction geometry through a drawing and back"
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting sketch construction'
