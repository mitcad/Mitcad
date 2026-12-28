#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: core/model-api/src/sketch_simplify_spline.rs
# check-all sources: tools/ui-scripts/sketch-simplify-spline.mitcad-ui tools/ui-scripts/sketch-simplify-spline.json
# Simplify Spline (mitcad#5550), the shared input script
# tools/ui-scripts/sketch-simplify-spline.mitcad-ui (also run by
# tools/ui-windows-sketch-simplify-spline-test.ps1 and
# tools/ui-macos-sketch-simplify-spline-test.sh), in the Floating and the
# Docked layout: the Sketch tab's Modify menu offers it; from a spline's
# context menu the preview takes its five inner points out with the
# original drawn behind it, Show Curvature combs it, a tolerance of 0 is
# not built, Cancel changes nothing; OK is one undo step; Undo and Redo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-simplify-spline-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-simplify-spline.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-simplify-spline.mitcad-ui" > "$MITCAD_TEST_INPUT"
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  # A design of its own per layout: the script saves it simplified.
  export MITCAD_TEST_WORK=$WORK/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$CLI" run "$here/ui-scripts/sketch-simplify-spline.json" --save "$MITCAD_TEST_WORK/simplify-spline.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/simplify-spline.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch simplify spline driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: previewed, cancelled, refused, simplified, undone and redone"
done
ui_finish 'UI sketch Simplify Spline'
