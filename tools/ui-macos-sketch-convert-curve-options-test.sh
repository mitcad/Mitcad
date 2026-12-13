#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp
# check-all sources: core/sketch core/model-api/src/sketch_convert_curve.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-convert-curve-options.mitcad-ui tools/ui-scripts/sketch-convert-curve-options.json
# Run the shared Convert to Curve options workflow in both Qt layouts.
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-convert-curve-options}"
workflow=$UI_OUT/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-convert-curve-options.mitcad-ui" > "$workflow" || exit 1
export MITCAD_TEST_STEP_MS=100
UI_TIMEOUT=240
for layout in floating docked; do
  export MITCAD_TEST_WORK=$UI_OUT/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  design=$MITCAD_TEST_WORK/convert-curve-options.mitcad
  "$cli" run "$here/ui-scripts/sketch-convert-curve-options.json" --save "$design" \
    > "$MITCAD_TEST_WORK/setup.log" 2>&1 || { cat "$MITCAD_TEST_WORK/setup.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$workflow ui_run_app "sketch-convert-curve-options-$layout" \
    --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$design"
  ui_expect_log '^TestDriver: done' "$layout: fitted separate ends, kept the originals, undone and redone"
  ui_expect_no_log '^TestDriver: FAIL|OCCT view event failed' "$layout: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch Convert to Curve options; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch Convert to Curve options; evidence in $UI_OUT"
