#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp app/resources/layout/default.json
# check-all sources: core/model/src/features/sheet_seam.rs core/model/src/sheet/folded/seam.rs core/model/src/sheet/folded/cut.rs core/model/src/sheet/folded/relief.rs core/model/src/sheet/pick.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-corner-seam-rip.mitcad-ui tools/ui-scripts/sheet-corner-seam-rip.json
# Corner Seam and Rip (mitcad#3378) through their panels in the real UI,
# the shared input script tools/ui-scripts/sheet-corner-seam-rip.mitcad-ui
# (also run by tools/ui-windows-sheet-corner-seam-rip-test.ps1) on a design
# that mitcad-cli makes (tools/ui-scripts/sheet-corner-seam-rip.json): a
# Corner Seam of two walls picked in the view, opened again for each seam
# type and for a wider gap that trims a wall's bend; a Face Extents rip
# along a sketch line, and a Single Point rip at a sketch point opened again
# for a point clicked on its edge.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-corner-seam-rip-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-corner-seam-rip.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-corner-seam-rip.mitcad-ui
design=$work/sheet-corner-seam-rip.mitcad
"$cli" run "$here/ui-scripts/sheet-corner-seam-rip.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'corner seam and rip driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Corner Seam as F18' 'the corner seam was added'
ui_expect_log 'Edited F18' 'the corner seam was opened again and changed'
ui_expect_log 'Added Rip as F19' 'the face extents rip was added'
ui_expect_log 'Added Rip as F20' 'the single point rip was added'
ui_expect_log 'Edited F20' 'the single point rip took a point clicked on its edge'
ui_expect_log 'TestDriver: done' 'each seam type and a gap that trims a bend, a rip along a line and at a point'
ui_finish 'UI sheet corner seam and rip'
