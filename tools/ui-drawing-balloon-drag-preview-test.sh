#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingSheetView.hpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DrawingWorkspace.hpp app/drawings/MainWindowDrawings.cpp
# check-all sources: core/model-api/src/drawing_spacing.rs core/model-api/src/drawing_annotations.rs tools/cli
# check-all sources: tools/ui-scripts/drawing-balloon-drag-preview.mitcad-ui tools/ui-scripts/drawing-balloon-drag-preview.json
# A dragged balloon's preview (mitcad#4659, after mitcad#4558) through the
# real UI, the input script
# tools/ui-scripts/drawing-balloon-drag-preview.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-balloon-drag-preview.json:
# three components' top view with a Bill of Materials and its balloons):
# a balloon dragged on the view not shaded and on the shaded one shows its
# number where the pointer takes it, or at its snap on the grid, its leader
# still from its anchor; the drop commits it once, as its preview showed
# it; Esc during the drag commits nothing; its arrowhead slides along its
# edge; undo and redo take the move back and again. The view's shading is
# a layer of its own (MITCAD_SHADE_LAYER_AREAS=1), as a large assembly's
# is, and stays painted through the drags. The drop's and the Shaded
# change's times to the screen are printed as notes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-balloon-drag-preview-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-balloon-drag-preview.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-balloon-drag-preview.json" --save "$work/balloons.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_SHADE_LAYER_AREAS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-balloon-drag-preview.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/balloons.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'balloon drag preview driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# The times to the screen, for a reader of the output.
grep -E "^(Drawing [a-z_ ]+ shown in [0-9]+ ms|Drawing balloon 2 drag preview: |Drawing drag canceled)" "$UI_LOG" |
  sed 's/^/note: /' | head -40
ui_expect_log 'Drawing drag canceled (Esc): annotation 2' 'Esc ended the drag'
ui_expect_log 'TestDriver: done' 'the preview, the drop, Esc, the slide, undo and redo'
ui_finish "UI drawing balloon drag preview"
