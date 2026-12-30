#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-leaves/src/drawing/custom_table_def.rs
# check-all sources: core/model-drawing/src/custom_table.rs core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-custom-table.mitcad-ui tools/ui-scripts/drawing-view-sketch.json
# Custom Table (mitcad#5430, GitHub mitcad/Mitcad#1721) through the real
# UI, the input script tools/ui-scripts/drawing-custom-table.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-view-sketch.json:
# a plate in Drawing1's top view, the sheet's right half free): the
# reporter's 2 x 2 table placed by a click, a row and a column added and
# deleted from its panel, its cells typed in place, the numbers' column
# right-aligned and narrower, a row taller, one cell bold, a column's and a
# row's border dragged on the sheet; each one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-custom-table-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-custom-table.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-custom-table.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-view-sketch.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'custom table driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing table 1 cell 2,2 edited in place' 'the cells typed in place'
ui_expect_log 'cells "LENGTH" left bold | "120" right normal / "WIDTH" left normal | "45.5" right normal' \
  'the reporter'"'"'s table: numbers right-aligned, one cell bold'
ui_expect_log 'Drawing table 1 row 1 dragged to ' 'a row'"'"'s border dragged on the sheet'
ui_expect_log 'TestDriver: done' 'the script ran to its end'
ui_finish 'UI drawing custom table'
