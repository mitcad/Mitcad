#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: core/model-api/src/sketch_convert_curve.rs
# check-all sources: tools/ui-scripts/sketch-convert-curve-options.mitcad-ui tools/ui-scripts/sketch-convert-curve-options.json
# Convert to Curve's options (mitcad#4133), the input script
# tools/ui-scripts/sketch-convert-curve-options.mitcad-ui, in the Floating
# and the Docked layout: a double-clicked line-arc-line path previewed as
# one spline with the readout of its deviation, the tolerance in use and
# its control points, also with Keep Originals; Show Curvature combs the
# previewed spline and takes the comb away again; Cancel changes nothing;
# Start Tangent and End Position fit the spline independently at each end.
# Keep Originals and OK keep the pieces as construction geometry, one undo
# step; Undo and Redo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-convert-curve-options-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-convert-curve-options.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-convert-curve-options.mitcad-ui" > "$MITCAD_TEST_INPUT"
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  # A design of its own per layout: the script saves it converted.
  export MITCAD_TEST_WORK=$WORK/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$CLI" run "$here/ui-scripts/sketch-convert-curve-options.json" --save "$MITCAD_TEST_WORK/convert-curve-options.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/convert-curve-options.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch convert curve options driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: previewed, combed, cancelled, fitted separate ends, kept the originals, undone and redone"
done
ui_finish 'UI sketch Convert to Curve options'
