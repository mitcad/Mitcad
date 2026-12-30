#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch app/OcctViewer.cpp app/OcctViewer.hpp app/view/OcctViewerSketchView.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowSelection.cpp app/framework/CommandSession.cpp app/framework/CommandRegistry.cpp app/commands/SketchCommands.cpp
# check-all sources: app/MainWindowPanelHelp.cpp app/framework/PreferenceLinks.cpp
# check-all sources: core/model-api/src/drawing_sketch_editor.rs core/model-api/src/drawing_sketches.rs
# check-all sources: tools/ui-scripts/drawing-sketch-panels.mitcad-ui tools/ui-scripts/drawing-sketch-panels.json
# The Design sketch editor on the sheet (mitcad#6318) through the real UI,
# the input script tools/ui-scripts/drawing-sketch-panels.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drawing-sketch-panels.json:
# a plate, its top view at 2:1 with Sketch1, a rectangle, and an empty
# Sheet2): Line and Sketch Dimension started by their keys with their
# buttons checked; Offset, Sketch Fillet and Project with their panels
# beside the sheet, Project's without a settings button (mitcad#6815);
# Sheet2 chosen while Offset's panel is open, which takes its preview back
# and finishes the sketch as one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-panels-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sketch-panels.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-panels.json" --save "$work/panels.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-panels.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/panels.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch panels driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch tool Line' 'Line by its key'
ui_expect_log 'Sketch tool Sketch Dimension' 'Sketch Dimension by its key'
ui_expect_log 'Added Offset' 'Offset applied on the sheet'
ui_expect_log 'Added Sketch Fillet' 'Sketch Fillet applied on the sheet'
ui_expect_log 'Projected 1 item(s)' 'an edge of the view projected'
ui_expect_log 'Drawing sketch left for another sheet: Sketch1' 'the sketch finished when Sheet2 was chosen'
ui_expect_log 'TestDriver: done' 'the sheet took the commands'
ui_finish 'UI drawing sketch panels'
