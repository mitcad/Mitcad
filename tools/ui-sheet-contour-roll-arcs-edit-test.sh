#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet core/model-base/src/sheet_rolled.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-roll-arcs-edit.mitcad-ui tools/ui-scripts/sheet-contour-roll-arcs-edit.json
# Edit Feature on an Unfold of a path's arc of a contour roll and on a
# Refold of a roll's turn about its axis (mitcad#6200) through the real UI,
# the input script tools/ui-scripts/sheet-contour-roll-arcs-edit.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/sheet-contour-roll-arcs-edit.json). Each edit fills its
# Bends row with a face the body has on the arc and highlights it with no
# pick missing on the body, the Unfold's Fixed Face where it was picked,
# and OK unchanged keeps the definition and the body in place.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-roll-arcs-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-contour-roll-arcs-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-roll-arcs-edit.mitcad-ui
design=$work/sheet-contour-roll-arcs-edit.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-roll-arcs-edit.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet contour roll arcs edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'bends face F4:side(c3)' "the edit loaded and highlighted a face of the path's arc"
ui_expect_log 'Edited F7' "the path arc's Unfold was edited"
ui_expect_log 'bends face F6:side(c3)' "the edit loaded and highlighted a face of the roll's turn"
ui_expect_log 'Edited F9' "the turn's Refold was edited"
ui_expect_log 'TestDriver: done' "editing the Unfold and the Refold of a contour roll's arcs kept them as they were"
ui_finish 'UI sheet contour roll arcs edit'
