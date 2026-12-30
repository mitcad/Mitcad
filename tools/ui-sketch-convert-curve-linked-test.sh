#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/framework/TestDriver.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/model-api/src/sketch_convert_curve.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-convert-curve-linked.mitcad-ui tools/ui-scripts/sketch-convert-curve-linked.json
# Edit Convert to Curve (mitcad#4153), the input script
# tools/ui-scripts/sketch-convert-curve-linked.mitcad-ui, in the Floating
# and the Docked layout: a spline that follows its original pieces opens
# Edit Convert to Curve with the stored settings; Cancel changes nothing;
# a new Maximum Control Points and OK store it, one undo step that keeps the
# spline; the panel opens again with it; Undo and Redo.
#
# Kept in the tests' cleanup, with its script and design:
# no other test tells that Edit Convert to Curve opens as stored.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-convert-curve-linked-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-convert-curve-linked.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-convert-curve-linked.mitcad-ui" > "$MITCAD_TEST_INPUT"
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  # A design of its own per layout: the script saves it edited.
  export MITCAD_TEST_WORK=$WORK/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$CLI" run "$here/ui-scripts/sketch-convert-curve-linked.json" --save "$MITCAD_TEST_WORK/convert-curve-linked.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/convert-curve-linked.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch convert curve linked driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: opened with the stored settings, cancelled, edited, opened again, undone and redone"
done
ui_finish 'UI sketch Edit Convert to Curve'
