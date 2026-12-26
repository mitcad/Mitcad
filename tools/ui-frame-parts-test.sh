#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/framework/StepTimings.hpp app/framework/Diagnostics.hpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/frame-parts.mitcad-ui
# The name of a frame's timed part in the UI tests' slow steps says what
# the frame drew (mitcad#6552, docs/development.md "Slow steps"), on the
# demo block (tools/ui-scripts/frame-parts.mitcad-ui):
#   - a step that drags the view (the orientation cube's Pan and Zoom
#     controls, the middle button) logs its frames as "frame of the whole
#     scene": the camera moves inside the frame. A drag's frames before
#     its first move and after its last one keep the scene, so most of the
#     step's frames are counted, not all;
#   - the pointer brought from one face to another logs its highlight as
#     "frame over the kept scene".
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-frame-parts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/frame-parts.mitcad-ui
export MITCAD_TEST_STEP_PARTS=1
export MITCAD_LOG_ORIENTATION_CUBE=1
# More moves than the driver's 8, so that the drag's own frames are far
# more than those of its press and release.
export MITCAD_TEST_DRAG_STEPS=20

# frames PART FROM TO: how many frames named PART the driver's steps logged,
# from the first step whose text begins with FROM to the first one after it
# (or itself) that begins with TO; to the script's end without TO.
frames() {
  awk -v part="$1" -v from="$2" -v to="$3" '
    /^TestDriver: line [0-9]+: / {
      step = $0
      sub(/^TestDriver: line [0-9]+: /, "", step)
      if (ended) inside = 0
      if (!inside && !ended && index(step, from) == 1) inside = 1
      if (inside && to != "" && index(step, to) == 1) ended = 1
      next
    }
    inside && /^TestDriver: parts of line [0-9]+ / {
      count = split($0, parts, /; |\): /)
      for (i = 1; i <= count; i++) {
        if (index(parts[i], part " ") != 1) continue
        times = 1
        if (match(parts[i], /, [0-9]+ times$/)) times = substr(parts[i], RSTART + 2) + 0
        total += times
      }
    }
    END { print total + 0 }' "$UI_LOG"
}

# drag_frames STEP DESCRIPTION: the drag step's frames drew the whole scene.
drag_frames() {
  local whole kept
  whole=$(frames 'frame of the whole scene' "$1" "$1")
  kept=$(frames 'frame over the kept scene' "$1" "$1")
  if [ "$whole" -lt 3 ] || [ "$whole" -le "$kept" ]; then
    ui_fail "$2: $whole frame(s) of the whole scene, $kept over the kept scene"
  fi
  echo "ok   $2: $whole frame(s) of the whole scene, $kept over the kept scene"
}

ui_start_display
ui_start_app --ui=qt --no-mcp --demo --chrome=floating
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the frame parts script timed out"; exit 1; }
wait "$UI_RUNNER" || {
  grep '^TestDriver' "$UI_LOG" | tail -40 >&2
  ui_fail "the frame parts script failed"
  exit 1
}
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps completed"
grep '^TestDriver: parts of line .*frame' "$UI_LOG"

drag_frames "drag-from '^Orientation cube Pan control" "a drag of the cube's Pan control"
drag_frames "drag-from '^Orientation cube Zoom control" "a drag of the cube's Zoom control"
drag_frames 'drag 60 70' "a drag of the middle button"

# From the second face on: the first one's hover may bring the pointer into
# the view.
whole=$(frames 'frame of the whole scene' 'move-view-point 60,20,10' '')
kept=$(frames 'frame over the kept scene' 'move-view-point 60,20,10' '')
if [ "$kept" -lt 1 ] || [ "$kept" -le "$whole" ]; then
  ui_fail "hovers: $kept frame(s) over the kept scene, $whole of the whole scene"
fi
echo "ok   hovers: $kept frame(s) over the kept scene, $whole of the whole scene"
ui_finish 'UI frame parts: a drag draws the whole scene, a hover keeps it'
