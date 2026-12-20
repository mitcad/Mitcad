#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawings.rs
# check-all sources: core/model-drawing/src/annotate.rs core/model-drawing/src/sheet.rs
# check-all sources: core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-annotation-color.mitcad-ui tools/ui-scripts/drawing-annotation-color.json
# Color and Text Color (mitcad#5680) through the real UI, the input script
# tools/ui-scripts/drawing-annotation-color.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-annotation-color.json: a block
# in a front view with a dimension and a leader note, a text and a custom
# table on the sheet): the Drawing panel's Color and Text Color of a
# dimension, a note, a table and a text each send edit_drawing_annotation's
# color and text_color, the sheet draws them; a multiple selection's Text
# Color sets both as one step, one Ctrl+Z undoes it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-annotation-color-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-annotation-color.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-annotation-color.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-annotation-color.json" --save "$work/block.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'annotation color driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing panel Color: red' 'the panel colors a dimension and a note'
ui_expect_log 'Drawing panel Text Color: auto' 'the panel gives a text the sheet'"'"'s ink apart from its lines'
ui_expect_log 'Drawing panel Text Color: green' 'a table'"'"'s cells in a color of their own'
ui_expect_log '"text_color":null' 'Same as Color for a multiple selection'
ui_expect_log 'TestDriver: done' 'Color and Text Color set in the panel and for a selection, undone'
ui_finish 'UI drawing annotation color'
