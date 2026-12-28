#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: core/model-api/src/sketch_convert_curve.rs
# check-all sources: tools/ui-scripts/sketch-convert-curve.mitcad-ui tools/ui-scripts/sketch-convert-curve.json
# Convert to Curve (mitcad#3633), the shared input script
# tools/ui-scripts/sketch-convert-curve.mitcad-ui (also run by
# tools/ui-windows-sketch-convert-curve-test.ps1 and
# tools/ui-macos-sketch-convert-curve-test.sh), in the Floating and the
# Docked layout: the Sketch tab's Modify menu offers it; a double-clicked
# path of seven lines previewed as one spline and cancelled with nothing
# changed; a tolerance the fit cannot meet refused; OK makes one spline on
# the path's end points as one undo step; Undo and Redo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-convert-curve-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-convert-curve.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-convert-curve.mitcad-ui" > "$MITCAD_TEST_INPUT"
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  # A design of its own per layout: the script saves it converted.
  export MITCAD_TEST_WORK=$WORK/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$CLI" run "$here/ui-scripts/sketch-convert-curve.json" --save "$MITCAD_TEST_WORK/convert-curve.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/convert-curve.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch convert curve driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: previewed, cancelled, refused, converted, undone and redone"
done
ui_finish 'UI sketch Convert to Curve'
