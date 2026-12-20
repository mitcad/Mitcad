#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-drawing/src/annotate.rs
# check-all sources: core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-hide-end.mitcad-ui tools/ui-scripts/drawing-hide-end.json
# A dimension's Ends (mitcad#5481) through the real UI, the input script
# tools/ui-scripts/drawing-hide-end.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/drawing-hide-end.json: a block in a front view
# with a horizontal and a vertical dimension): the panel's Ends row (Both,
# Left, Right; Top, Bottom) and the context menu's Ends submenu each send
# edit_drawing_annotation's hide_end, Both sends null, Ctrl+Z undoes one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-hide-end-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-hide-end.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-hide-end.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-hide-end.json" --save "$work/block.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hide end driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing panel Ends: Left' 'the panel row keeps the left end'
ui_expect_log '"hide_end":"first"' 'the menu hides an end'
ui_expect_log '"hide_end":null' 'Both shows both ends again'
ui_expect_log 'TestDriver: done' 'Ends chosen in the panel and the context menu, undone'
ui_finish 'UI drawing hide end'
