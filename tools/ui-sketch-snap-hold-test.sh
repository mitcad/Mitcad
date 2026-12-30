#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs
# check-all sources: core/model-api/src/sketch_clipboard.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-snap-hold.mitcad-ui tools/ui-scripts/sketch-snap-hold.json
# check-all sources: tools/ui-scripts/sketch-snap-hold-check.json
# Placements held where the snap marker showed (mitcad#1645, GitHub
# mitcad/Mitcad#245), the shared input script
# tools/ui-scripts/sketch-snap-hold.mitcad-ui on a design mitcad-cli makes
# (tools/ui-scripts/sketch-snap-hold.json): a circle pasted with its centre on
# a point, another moved by Move/Copy's handle onto a point, and a Point to
# Point copy onto a point are held there, and their centres follow the points
# in the saved design (tools/ui-scripts/sketch-snap-hold-check.json); a text's
# frame dragged between two points, a 3-Point Arc through a point and a Center
# Point Arc ending on a point are held there too. A Center Point Arc whose last
# click is on a line from its center (mitcad#7597, GitHub
# mitcad/Mitcad#2050) is held on that line where its end lies, not where
# the click was, and stays on it when dragged.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-snap-hold-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-snap-hold.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms,
# as tools/ui-sheet-hem-test.sh (mitcad#7737): with the arcs of mitcad#7597
# the test took 46 s, and the settles of its some 130 inputs come to 32 s. The
# script waits for what each step shows (a logged line, the undo depth, the
# view's places), not for a time.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
# The scene drawn at half the view's width and height, as
# tools/ui-create-test.sh: the test never reads the view's pixels.
export MITCAD_VIEWPORT_SCALE=0.5
# Smooth view transitions off: a sketch's entry and Fit move the camera at
# once, not in a glide of frames that the next input could meet.
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-snap-hold.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-snap-hold.json" --save "$work/hold.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/hold.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'snap hold driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Paste of p10 dropped on point p3' 'the pasted centre is held on the point'
ui_expect_log 'Sketch handle holds p9 where it was dropped: point p5' "the handle's drop holds the centre"
ui_expect_log ' held through point p5' "the 3-Point Arc's middle click holds it through the point"
ui_expect_log 'TestDriver: done' 'pasted, moved, copied, framed and arc points held where they were dropped'
"$cli" run "$here/ui-scripts/sketch-snap-hold-check.json" --open "$work/hold.mitcad" ||
  ui_fail 'the saved holds do not keep the centres on their points'
ui_finish 'UI sketch placements held where the snap marker showed'
