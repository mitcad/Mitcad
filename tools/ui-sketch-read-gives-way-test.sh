#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DocumentSession.cpp app/framework/DocumentSession.hpp
# check-all sources: app/MainWindowJobs.cpp app/sketch app/framework/TestDriverModel.cpp
# check-all sources: app/framework/TestDriverEnvironment.cpp
# check-all sources: app/framework/TestDriverSketch.cpp core/model/src/document/plane_geometry.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-read-gives-way.json
# check-all sources: tools/ui-scripts/sketch-read-gives-way-rectangle.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-read-gives-way-dimension.mitcad-ui
# A sketch's read of the body geometry out of the plane, off the UI thread,
# that is slow to give way to the user's next action (mitcad#3826): the
# window keeps running while it waits, and the action is done once, after
# the read ended cancelled, without the read's items. Through the real UI
# on a design that mitcad-cli makes (tools/ui-scripts/sketch-read-gives-way.json:
# a 60 x 40 x 20 block, Sketch2 on its top face with one line), the test's
# worker gate (hold-model-query) holding the read through its cancel, as a
# worker inside one long kernel step is; two runs, one per input script:
#   tools/ui-scripts/sketch-read-gives-way-rectangle.mitcad-ui: a
#   2-Point Rectangle committed while the read is held;
#   tools/ui-scripts/sketch-read-gives-way-dimension.mitcad-ui: a Sketch
#   Dimension accepted with Return while the read is held.
# Before, the window waited for the worker without its events (the driver
# timed out here); a report saw it stand still for over 90 s.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-read-gives-way-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-read-gives-way.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_TIMING=1
"$cli" run "$here/ui-scripts/sketch-read-gives-way.json" --save "$work/block.mitcad" || exit 1

# No item of the cancelled read taken: after its "cancelled" line, no
# "Sketch body geometry out of the plane" line before a read that ended
# ("done in").
stale_items() {
  awk '/Computing body geometry cancelled after / { cancelled = 1 }
       /Computing body geometry done in / { cancelled = 0 }
       /Sketch body geometry out of the plane: / && cancelled { found = 1 }
       END { exit found ? 0 : 1 }' "$UI_LOG"
}

# $1 the input script's name, $2 the line of the action done, $3 what it is.
run_case() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-read-gives-way-$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/block.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out (the window waited without its events)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Computing body geometry: gives way after ' "$1: the held read was asked to give way"
  ui_expect_log 'Computing body geometry: waits to give way' "$1: the window waited for it with its events running"
  ui_expect_log 'Computing body geometry cancelled after ' "$1: the read ended cancelled"
  local done
  done=$(grep -c "^$2" "$UI_LOG")
  [ "$done" = 1 ] || ui_fail "$1: $3 $done times, not once"
  echo "ok   $1: $3 once"
  if stale_items; then
    ui_fail "$1: items of the cancelled read were taken"
  fi
  echo "ok   $1: nothing of the cancelled read taken"
  ui_expect_log 'TestDriver: done' "$1: $3 while the read gave way"
}

ui_start_display
run_case rectangle 'Added rectangle ' 'the rectangle added'
run_case dimension 'Added dimension ' 'the dimension added'
ui_finish 'UI sketch read gives way'
