#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp core/model/src/sheet/pick_walls.rs core/model/src/document/sheet_walls.rs
# check-all sources: core/model/src/document/flat_patterns.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-bend-edit-piece.mitcad-ui tools/ui-scripts/sheet-bend-edit-piece.json
# A Bend on one piece of a side that the body has as one edge and the sheet in
# two pieces, edited in its panel without a new pick, stays on that piece
# (mitcad#7820): the input script
# tools/ui-scripts/sheet-bend-edit-piece.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-bend-edit-piece.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-bend-edit-piece-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-bend-edit-piece.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-bend-edit-piece.mitcad-ui
design=$work/sheet-bend-edit-piece.mitcad
"$cli" run "$here/ui-scripts/sheet-bend-edit-piece.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet bend edit piece driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Edited F11' 'the Bend was edited'
ui_expect_log 'TestDriver: done' 'the Bend stays on the piece of the side it was made on'
ui_finish 'UI sheet bend edit piece'
