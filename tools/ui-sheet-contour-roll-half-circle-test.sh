#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet core/model-base/src/sheet_rolled.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-roll-half-circle.mitcad-ui tools/ui-scripts/sheet-contour-roll-half-circle.json
# Unfold's Bends on contour rolls whose section is arcs alone (mitcad#6290)
# through the real UI, the input script
# tools/ui-scripts/sheet-contour-roll-half-circle.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-contour-roll-half-circle.json):
# an edit of an Unfold of the path's arc highlights it as a wall of the
# roll and OK unchanged keeps it; in a new Unfold the curved face takes the
# section's arc, which the panel says, and a wall the turn about the axis.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-roll-half-circle-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-contour-roll-half-circle.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-roll-half-circle.mitcad-ui
design=$work/sheet-contour-roll-half-circle.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-roll-half-circle.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet contour roll half circle driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'bends face F4:side(c4)' "the edit loaded and highlighted a face of the path's arc"
ui_expect_log 'Edited F7' "the path arc's Unfold was edited"
ui_expect_log "takes the arc of the roll's section" "the panel said that a curved face takes the section's arc"
ui_expect_log 'Added Unfold as F8' 'a wall of the roll opened its turn about the axis'
ui_expect_log 'TestDriver: done' 'Bends took the arcs of rolls with a section of arcs alone'
ui_finish 'UI sheet contour roll half circle'
