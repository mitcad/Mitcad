#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchClipboard.cpp app/sketch/SketchClipboardData.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_sketch.rs core/model-api/src/sketch_clipboard.rs core/model-api/src/drafting_clip.rs core/drafting/src/sketch_interop.rs core/drafting/src/clipboard.rs core/sketch/src/dxf.rs
# check-all sources: tools/ui-scripts/drafting-sketch-interop.mitcad-ui tools/ui-scripts/drafting-sketch-interop.json
# Sketch interop of 2D drafting (mitcad#4754): the shared input script
# tools/ui-scripts/drafting-sketch-interop.mitcad-ui of
# tools/ui-drafting-sketch-interop-test.sh in the Qt frontend: a sketch's
# line pasted by a drawing's PasteClip, a drawing's circle pasted by the
# sketch's Paste.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-sketch-interop-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-sketch-interop.json" --save "$MITCAD_TEST_WORK/interop.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-interop.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-sketch-interop --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/interop.mitcad"
ui_expect_log '^Drafting clip given from a sketch: 1 entities$' "the sketch's copy given to the command line as a drafting clip"
ui_expect_log '"undo":"PasteClip in the paper space of Sheet1 of Drawing1"' "PasteClip pasted the sketch's line as one undo step"
ui_expect_log '^TestDriver: model text entity[.]end = \[120,100\]$' "the sketch's line pasted at the typed point"
ui_expect_log '^Drafting clip copied: 1 entities$' 'CopyBase copied the circle'
ui_expect_log '1 curve[(]s[)], 1 point[(]s[)], 0 text[(]s[)] of a drawing, 0 left out$' "the sketch's Paste placed the drawing's circle"
ui_expect_log '^TestDriver: done' 'copied from a sketch into a drawing and back'
ui_expect_no_log 'TestDriver: FAIL' 'no failed interop assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting sketch interop'
