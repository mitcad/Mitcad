#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowAnnotations.cpp app/MainWindowMeasurements.cpp app/MainWindow.cpp app/OcctViewer.cpp
# check-all sources: app/view/MeasurementDrawing.cpp app/view/MeasurementOverlay.cpp app/view/AnnotationsWindow.cpp
# check-all sources: app/framework/TestDriver.cpp core/model-api/src/annotations.rs core/model-api/src/analysis.rs tools/cli
# check-all sources: core/ffi-kernel/src/kernel/analysis.rs core/cpp/bridge/analysis.cpp geometry/analysis/src/measure.cpp
# check-all sources: tools/ui-scripts/annotation-selection.mitcad-ui tools/ui-scripts/annotation-selection.json
# check-all sources: tools/ui-scripts/annotation-selection-check.json
# Annotations selected, deleted and dragged in the view through the real UI
# (mitcad#6677, GitHub mitcad/Mitcad#1806), the shared input script
# tools/ui-scripts/annotation-selection.mitcad-ui (also run by
# tools/ui-windows-annotation-selection-test.ps1 and
# tools/ui-macos-annotation-selection-test.sh) on a design mitcad-cli makes
# (annotation-selection.json): the reported ring and a component placed
# twice.
#   - Floating: what an annotation is attached to is outlined while it is
#     selected in the view or in the Annotations window, and only that; a
#     click on empty space takes it away; the ring made 15 mm high takes the
#     arrows and the outline along; Delete removes the annotation alone, a
#     body selected before it; a length's text dragged takes its line and
#     arrows, face on and obliquely, one undo step each; saved.
#   - Docked, whose window has another view, keys and Browser: the same on
#     the design the Floating run saved, so that the dragged length is
#     opened again first.
#   - The saved design keeps every annotation and both bodies
#     (annotation-selection-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-annotation-selection-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-annotation-selection.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/annotation-selection.mitcad
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/annotation-selection.mitcad-ui
"$cli" run "$here/ui-scripts/annotation-selection.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$design"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: selected, outlined, deleted and dragged"
  "$cli" run "$here/ui-scripts/annotation-selection-check.json" --open "$design" > "$work/check.log" 2>&1 || {
    cat "$work/check.log"
    ui_fail "$layout: the saved design is not as annotation-selection-check.json has it"
  }
  echo "ok   $layout: the saved design keeps every annotation and both bodies"
done
ui_finish 'UI annotation selection'
