#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchController.cpp app/sketch/DrawingConstraints.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-slot-direction.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-slot-direction.json
# A straight slot's direction inferred at its second click (mitcad#5470)
# through the real UI, the input script
# tools/ui-scripts/sketch-slot-direction.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-slot-direction.json): a Center
# to Center Slot, an Overall Slot and a Center Point Slot (with a typed
# Length) whose second click is a few pixels off level or plumb show the
# Horizontal or Vertical symbol and get that constraint on their centre
# line; a slot clicked 12 px off level gets none; with Add constraints
# while drawing off, no symbol and no constraint.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-slot-direction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-slot-direction.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-slot-direction.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-slot-direction.json" --save "$work/slots.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/slots.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'slot direction driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch tool glyph: horizontal' 'the Horizontal symbol shown near level'
ui_expect_log 'Sketch tool glyph: vertical' 'the Vertical symbol shown near plumb'
ui_expect_log 'Constraint added automatically: horizontal' 'a slot drawn near level is horizontal'
ui_expect_log 'Constraint added automatically: vertical' 'a slot drawn near plumb is vertical'
ui_expect_log 'add constraints while drawing is off' 'the direction skipped while the preference is off'
ui_expect_log 'TestDriver: done' 'slot directions inferred, none far off the axes or with the preference off'
ui_finish 'UI sketch slot direction'
