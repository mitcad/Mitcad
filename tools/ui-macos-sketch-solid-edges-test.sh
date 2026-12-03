#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/framework/TestDriverViewPixels.cpp app/framework/TestDriver.cpp tools/cli
# Exposed sketch curves drawn solid (mitcad#3035, GitHub mitcad/Mitcad#1043)
# on macOS in Qt, as tools/ui-sketch-solid-edges-test.sh on Linux: the shared
# input script tools/ui-scripts/sketch-solid-edges.mitcad-ui on the design
# tools/ui-scripts/sketch-solid-edges.json makes. In the core profile a line
# wider than a pixel is a quad (OCCT port patch 1840); each edge of the two
# fully constrained rectangles, drawn over its wider halo at the same depth,
# must read solid from the view's pixels in the 3D view, while the sketch is
# edited and after Finish Sketch.
# Usage: tools/ui-macos-sketch-solid-edges-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-solid-edges-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-solid-edges.json" --save "$MITCAD_TEST_WORK/solid-edges.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-solid-edges.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app sketch-solid-edges --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/solid-edges.mitcad"
ui_expect_log '^Sketches through the bodies: F1 8 curve' 'the finished sketch and its two profiles drawn through the bodies'
ui_expect_log '^TestDriver: view line solid: ' 'the edges read from the view'
ui_expect_log '^Editing sketch F1 \(Sketch1\)' 'the sketch edited'
ui_expect_log '^TestDriver: done' 'exposed sketch edges solid'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
# A lone pixel the step let through (a curve and its halo at one depth
# rounding apart), with the model point and the frame's pixels around it,
# shown in the test's own output whether it passed or not.
grep -E '^TestDriver: view line solid: .*other one' "$UI_LOG_FILE" | sed 's/^/note: /' || true
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt sketch solid edges'
