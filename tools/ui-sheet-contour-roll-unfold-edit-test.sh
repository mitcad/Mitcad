#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-roll-unfold-edit.mitcad-ui tools/ui-scripts/sheet-contour-roll-unfold-edit.json
# Unfold and Refold of a contour roll (mitcad#5719, GitHub #1793) and Edit
# Feature on the Unfold (mitcad#5874) through the real UI, the input script
# tools/ui-scripts/sheet-contour-roll-unfold-edit.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/sheet-contour-roll-unfold-edit.json):
# a roll along a path and a roll about an axis are each laid flat by an
# Unfold from a face of the roll; editing the Unfold fills its Fixed Face
# row with a face the roll's body has and highlights it, and OK unchanged
# keeps the Unfold's definition and the flat body; Refold rolls each roll
# again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-roll-unfold-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-contour-roll-unfold-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-roll-unfold-edit.mitcad-ui
design=$work/sheet-contour-roll-unfold-edit.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-roll-unfold-edit.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet contour roll unfold edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Unfold as F7' 'the path roll was laid flat'
ui_expect_log 'Unfold input picks highlighted: stationary face F4:side(c1) of F4.b0' \
  "the edit loaded and highlighted a face of the path roll's body"
ui_expect_log 'Edited F7' "the path roll's Unfold was edited"
ui_expect_log 'Added Refold as F8' 'the path roll was rolled again'
ui_expect_log 'Added Unfold as F9' 'the axis roll was laid flat'
ui_expect_log 'Unfold input picks highlighted: stationary face F6:side(c1) of F6.b0' \
  "the edit loaded and highlighted a face of the axis roll's body"
ui_expect_log 'Edited F9' "the axis roll's Unfold was edited"
ui_expect_log 'Added Refold as F10' 'the axis roll was rolled again'
ui_expect_log 'TestDriver: done' 'editing the Unfold of a contour roll kept it as it was'
ui_finish 'UI sheet contour roll unfold edit'
