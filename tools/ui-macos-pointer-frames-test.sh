#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/FrameQueue.hpp app/view/ViewPaintLayer.cpp app/view/OcctViewerSketchView.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchView.hpp app/framework/TestDriverPointerFrames.cpp
# check-all sources: tools/ui-scripts/pointer-frames.mitcad-ui tools/ui-scripts/pointer-frames.json tools/ui-scripts/pointer-frames.awk
# The view follows a pointer that moves faster than its frames reach the
# screen (mitcad#8159, GitHub mitcad/Mitcad#2161), on macOS, whose moves the
# system does not merge and whose frames Apple's OpenGL presents: the steps of
# tools/ui-pointer-frames-test.sh on the small design, every frame held back
# 60 ms. It says nothing about a graphics card's or the compositor's speed.
# Usage: tools/ui-macos-pointer-frames-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-pointer-frames-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/pointer-frames.json" --save "$MITCAD_TEST_WORK/small.mitcad" || exit 1
MITCAD_LOG_TIMING=1 MITCAD_TEST_FRAME_HOLD_MS=60 MITCAD_TEST_INPUT=$here/ui-scripts/pointer-frames.mitcad-ui \
  ui_run_app pointer-frames --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/small.mitcad"
ui_expect_log '^TestDriver: done' 'every frame shows the newest moves'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
read -r steps frames drops <<< "$(awk -f "$here/ui-scripts/pointer-frames.awk" "$UI_LOG_FILE")"
echo "note: $steps drag steps for $frames frames, $drops drop(s)"
[ "$steps" -ge 2 ] && [ "$steps" -le $((frames + 3)) ] || ui_fail "$steps drag steps for $frames frames"
[ "$drops" -eq 1 ] || ui_fail "the drag was committed $drops times"
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt frames that follow fast pointer moves'
