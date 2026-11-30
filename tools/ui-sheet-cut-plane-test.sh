#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp app/resources/layout/default.json
# check-all sources: core/model/src/features/sheet_cut.rs core/model/src/sheet/folded/plane_trim.rs core/model/src/sheet/folded/cut.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-cut-plane.mitcad-ui tools/ui-scripts/sheet-cut-plane.json
# Sheet Cut, Type To Plane (mitcad#2675, mitcad#2733) through the real UI,
# the input script tools/ui-scripts/sheet-cut-plane.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/sheet-cut-plane.json): a box of
# four flanges leaning out at 70 degrees cut to a construction plane (the
# faces and the plane picked, the preview, OK), the plane's height edited
# with the cuts and the Flat Pattern following, the cut opened again as To
# Plane (Flip refused in words), and a straight sheet cut opened for an
# edit in its own type, Straight.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-cut-plane-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-cut-plane.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-cut-plane.mitcad-ui
design=$work/sheet-cut-plane.mitcad
"$cli" run "$here/ui-scripts/sheet-cut-plane.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet cut to plane driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Sheet Cut as F11' 'the cut to the plane was added'
ui_expect_log 'Edited F8' 'the plane moved to 25 mm'
ui_expect_log 'Editing F10 with Sheet Cut' 'the straight cut opened for an edit'
ui_expect_log 'TestDriver: done' 'cut to a plane, the plane moved, the cut reopened, a straight cut edited'
ui_finish 'UI sheet cut to plane'
