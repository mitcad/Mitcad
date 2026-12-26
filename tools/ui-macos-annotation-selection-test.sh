#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowAnnotations.cpp app/MainWindowMeasurements.cpp app/view/MeasurementDrawing.cpp
# check-all sources: app/view/MeasurementOverlay.cpp app/framework/TestDriver.cpp core/model-api/src/annotations.rs tools/cli
# check-all sources: tools/ui-scripts/annotation-selection.mitcad-ui
# Annotations selected, deleted and dragged in the view (mitcad#6677) on
# macOS, the same shared script as the Linux and Windows tests'
# (tools/ui-scripts/annotation-selection.mitcad-ui) on the design that
# mitcad-cli makes (annotation-selection.json) in the Floating layout, then
# in the Docked one on the design saved there; each saved design checked
# with annotation-selection-check.json.
# Usage: tools/ui-macos-annotation-selection-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-annotation-selection}"
UI_TIMEOUT=140
mkdir -p "$UI_OUT/files"
design=$UI_OUT/files/annotation-selection.mitcad
"$2" run "$here/ui-scripts/annotation-selection.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for layout in floating docked; do
  MITCAD_TEST_WORK=$UI_OUT/files \
    MITCAD_TEST_INPUT=$here/ui-scripts/annotation-selection.mitcad-ui \
    ui_run_app "annotation-selection-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$design"
  ui_expect_log 'TestDriver: done' "$layout: selected, outlined, deleted and dragged"
  ui_expect_no_log '^TestDriver: FAIL' "$layout: no failed driver assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
  if "$2" run "$here/ui-scripts/annotation-selection-check.json" --open "$design" > "$UI_OUT/check-$layout.log" 2>&1; then
    ui_pass "$layout: the saved design (annotation-selection-check.json)"
  else
    cat "$UI_OUT/check-$layout.log" >&2
    ui_fail "$layout: the saved design (annotation-selection-check.json)"
    exit 1
  fi
done
[ "$UI_FAILURES" = 0 ] || exit 1
