#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionPreviewPicks.cpp app/MainWindowSelection.cpp app/OcctViewer.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-preview-own-picks.mitcad-ui tools/ui-scripts/sketch-preview-own-picks.json
# Clicks on what a sketch command's own applied preview made (mitcad#6690,
# GitHub mitcad/Mitcad#1927), the input script
# tools/ui-scripts/sketch-preview-own-picks.mitcad-ui: Offset's previewed
# copy of a circle, clicked before OK, is refused with its reason and the
# preview stays; it is drawn in the preview's colour until OK, in its own
# after it. Mirror's copy and its center point alike. Floating, then Docked:
# the status line that says the reason and the panel are each layout's own.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-preview-own-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-preview-own-picks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/sketch-preview-own-picks.json" --save "$work/preview.mitcad" || exit 1
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Picks on a sketch command's own preview, $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$work/preview.mitcad" "$MITCAD_TEST_WORK/preview.mitcad"
  export MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui
  sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
    "$here/ui-scripts/sketch-preview-own-picks.mitcad-ui" > "$MITCAD_TEST_INPUT"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/preview.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$layout: the previews' own curves and points are refused, OK makes the copies"
done
ui_finish "UI picks on a sketch command's own preview"
