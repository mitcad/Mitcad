#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DocumentSession.cpp app/framework/DocumentSession.hpp
# check-all sources: app/MainWindowJobs.cpp app/sketch app/framework/TestDriverModel.cpp
# check-all sources: app/framework/TestDriverEnvironment.cpp
# check-all sources: app/framework/TestDriverSketch.cpp core/model/src/document/plane_geometry.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-read-gives-way.json
# check-all sources: tools/ui-scripts/sketch-read-gives-way-rectangle.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-read-gives-way-dimension.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-read-gives-way-length.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-length-over-bodies.json
# check-all alone: its paints of 200 ms and more are counted against a limit
# A sketch's read of the body geometry out of the plane, off the UI thread,
# that is slow to give way to the user's next action (mitcad#3826): the
# window keeps running while it waits, and the action is done once, after
# the read ended cancelled, without the read's items. Through the real UI
# on a design that mitcad-cli makes (tools/ui-scripts/sketch-read-gives-way.json:
# a 60 x 40 x 20 block, Sketch2 on its top face with one line), the test's
# worker gate (hold-model-query) holding the read through its cancel, as a
# worker inside one long kernel step is; one run ("held") of two input
# scripts, one after the other in the same open sketch:
#   tools/ui-scripts/sketch-read-gives-way-dimension.mitcad-ui: a Sketch
#   Dimension accepted with Return while the read is held;
#   tools/ui-scripts/sketch-read-gives-way-rectangle.mitcad-ui: a
#   2-Point Rectangle committed while the read is held.
# Before, the window waited for the worker without its events (the driver
# timed out here); a report saw it stand still for over 90 s.
# A second run (mitcad#7744) is a report's: a side's length given and changed
# with Sketch Dimension over a knurled and a threaded body
# (tools/ui-scripts/sketch-length-over-bodies.json,
# tools/ui-scripts/sketch-read-gives-way-length.mitcad-ui), the read of the
# edges in the plane, which the tool waits for, held by the gate
# hold-model-read as long as the script looks at the window: it runs on
# meanwhile, and the frames of the value's placement stay quick over the
# thousands of edges of the two bodies. Each run prints how long its reads,
# commands and refreshes took, with its longest paint of the sketch overlay
# and its longest way from a pointer move to its frame: the first over the
# block alone, the second over the block and the rods.
#
# The steps wait for what the application logs, so the pause after each input
# is short (mitcad#7849: 250 ms after each input and two reads slept 4 s
# longer were most of the test's 31 s).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-read-gives-way-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-read-gives-way.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_TIMING=1 MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
"$cli" run "$here/ui-scripts/sketch-read-gives-way.json" --save "$work/block.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-length-over-bodies.json" --save "$work/bodies.mitcad" || exit 1

# No item of a cancelled read taken: after its "cancelled" line, no
# "Sketch body geometry out of the plane" or "Sketch section geometry" line
# before a read that ended ("done in").
stale_items() {
  awk '/Computing body geometry cancelled after / { cancelled = 1 }
       /Computing body geometry done in / { cancelled = 0 }
       /Sketch (body geometry out of the plane|section geometry): / && cancelled { found = 1 }
       END { exit found ? 0 : 1 }' "$UI_LOG"
}

# $1 the run's name, $2 its input script, $3 the design: the application run
# through it.
run_script() {
  export MITCAD_TEST_INPUT=$2
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/$3.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out (the window waited without its events)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  echo "$1: times of the reads, the commands and the refreshes:"
  grep -E '^Timing (sketch plane geometry|body geometry load|command|refresh): ' "$UI_LOG" | sed 's/^/  /'
  slowest 'view paint layer' ', sketch overlay'
  slowest 'pointer to frame' ''
}

# $1 a timing's name, $2 what its line also holds: its longest line.
slowest() {
  awk -v name="Timing $1: " -v holds="$2" '
    index($0, name) == 1 && (holds == "" || index($0, holds)) {
      ms = substr($0, length(name) + 1) + 0
      if (line == "" || ms > most) { most = ms; line = $0 }
    }
    END { print "  the longest: " (line == "" ? "no \"" name "\"" : line) }' "$UI_LOG"
}

# The sketch overlay's paints of 200 ms and more. One may be the machine's;
# with every spline of the bodies measured in each frame of a dimension's
# placement (mitcad#7744) each of those frames took 840 to 1090 ms.
slow_paints() {
  awk '/^Timing view paint layer: .*, sketch overlay/ && $5 + 0 >= 200 { n++ } END { print n + 0 }' "$UI_LOG"
}

# $1 the line of an action done, $2 what it is: done once in the held run.
once() {
  local count
  count=$(grep -c "^$1" "$UI_LOG")
  [ "$count" = 1 ] || ui_fail "held: $2 $count times, not once"
  echo "ok   held: $2 once"
}

ui_start_display
# Each script itself waits for its read to be asked to give way, for the
# window waiting with its events running and for the read ended cancelled.
cat "$here/ui-scripts/sketch-read-gives-way-dimension.mitcad-ui" \
  "$here/ui-scripts/sketch-read-gives-way-rectangle.mitcad-ui" > "$work/held.mitcad-ui"
run_script held "$work/held.mitcad-ui" block
ui_expect_log 'TestDriver: done' "held: both actions done while the read gave way, the window running"
once 'Added dimension ' 'the dimension added'
once 'Added rectangle ' 'the rectangle added'
if stale_items; then
  ui_fail "held: items of a cancelled read were taken"
fi
echo "ok   held: nothing of a cancelled read taken"
run_script length "$here/ui-scripts/sketch-read-gives-way-length.mitcad-ui" bodies
ui_expect_log 'TestDriver: done' "length: a side's length given and changed over the bodies, the window running"
slow=$(slow_paints)
if [ "$slow" -lt 3 ]; then
  echo "ok   length: the overlay painted without standing still ($slow paints of 200 ms or more)"
else
  ui_fail "length: $slow paints of the sketch overlay took 200 ms or more: the window stands still while the value is placed"
fi
ui_finish 'UI sketch read gives way'
