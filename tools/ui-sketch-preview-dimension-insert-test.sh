#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionPicks.cpp app/framework/CommandSessionPreviewPicks.cpp
# check-all sources: app/framework/CommandPanel.cpp app/MainWindowParameterPicks.cpp app/MainWindowSelection.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-preview-dimension-insert.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-preview-dimension-insert.json
# A click on a dimension of a sketch command's own applied preview while a
# value field has the keyboard (mitcad#6714), the input script
# tools/ui-scripts/sketch-preview-dimension-insert.mitcad-ui: Offset's
# previewed distance is not put into Offset Position and the status line
# says why; the sketch's own dimension goes in as before. Floating, then
# Docked: the panel with the field and the status line are each layout's
# own.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-preview-dimension-insert-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-preview-dimension-insert.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/sketch-preview-dimension-insert.json" --save "$work/preview.mitcad" || exit 1
export MITCAD_TEST_INPUT=$work/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-preview-dimension-insert.mitcad-ui" > "$MITCAD_TEST_INPUT"
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== A previewed dimension clicked for a value field, $layout"
  cp "$work/preview.mitcad" "$work/preview-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/preview-$layout.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$layout: the preview's dimension is refused, the sketch's own goes into the field"
done
ui_finish "UI a previewed dimension clicked for a sketch command's value field"
