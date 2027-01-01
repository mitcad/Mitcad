#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/FrameQueue.hpp app/view/MotionRelief.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/SketchView.hpp
# check-all sources: app/view/OcctViewerSketchView.cpp app/view/ViewPaintLayer.cpp tools/cli
# check-all sources: app/framework/TestDriverPointerFrames.cpp tools/ui-scripts/pointer-frames.mitcad-ui
# check-all sources: tools/ui-scripts/pointer-frames.json tools/ui-scripts/pointer-frames-large.mitcad-ui
# check-all sources: tools/ui-scripts/pointer-frames.awk tools/ui-scripts/motion-relief.json
# The view follows a pointer that moves faster than its frames reach the
# screen (mitcad#8159, GitHub mitcad/Mitcad#2161): orbits of a small and a large
# scene, there, back and let go, and with a sketch open the hover, a line's
# preview and a point's drag. Every frame is held back 60 ms. The steps are
# tools/ui-scripts/pointer-frames.mitcad-ui and pointer-frames-large.mitcad-ui.
# A drag takes no more steps than frames show. How a graphics card's queue is
# kept short is the unit test navigationTimingTests'.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pointer-frames-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-pointer-frames.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_FRAME_HOLD_MS=60
export MITCAD_LOG_TIMING=1
"$cli" run "$here/ui-scripts/pointer-frames.json" --save "$work/small.mitcad" || exit 1
"$cli" run "$here/ui-scripts/motion-relief.json" --save "$work/large.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; exit 1; }

# run_script design script: the application on it until its script has ended.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$work/$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$1: every frame shows the newest moves"
}

ui_start_display
run_script small pointer-frames
read -r steps frames drops <<< "$(awk -f "$here/ui-scripts/pointer-frames.awk" "$UI_LOG")"
[ "$steps" -ge 2 ] && [ "$steps" -le $((frames + 3)) ] ||
  ui_fail "$steps drag steps for $frames frames"
echo "ok   $steps drag steps for $frames frames"
[ "$drops" -eq 1 ] || ui_fail "the drag was committed $drops times"
run_script large pointer-frames-large
ui_finish 'UI frames that follow fast pointer moves'
