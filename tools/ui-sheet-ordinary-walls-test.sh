#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/SheetWallPicks.cpp core/model/src/sheet/pick.rs core/model/src/sheet/pick_walls.rs
# check-all sources: core/model/src/document/sheet_walls.rs core/model/src/document/flat_patterns.rs geometry/src/item_origin.cpp tools/cli
# check-all sources: tools/ui-scripts/sheet-ordinary-walls.mitcad-ui tools/ui-scripts/sheet-ordinary-walls.json
# A Flange picked in the view on the wall an Extrude cut left in a sheet and
# on the end of the material an Extrude joined, with no sheet feature after
# them (mitcad#7820), through the real UI: the input script
# tools/ui-scripts/sheet-ordinary-walls.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-ordinary-walls.json). The second wall is
# picked over the first one's preview, which names the walls anew; the flange
# edited again finds both walls on the body before it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-ordinary-walls-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-ordinary-walls.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-ordinary-walls.mitcad-ui
design=$work/sheet-ordinary-walls.mitcad
"$cli" run "$here/ui-scripts/sheet-ordinary-walls.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet ordinary walls driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added flange on 2 edges' "a flange on the cut's wall and on the joined material's end"
ui_expect_log 'TestDriver: done' 'the walls of ordinary features are picked, stored and found again in an edit'
ui_finish 'UI sheet ordinary walls'
