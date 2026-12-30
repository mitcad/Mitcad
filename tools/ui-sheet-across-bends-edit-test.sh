#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# check-all sources: tools/ui-scripts/sheet-across-bends-edit.mitcad-ui tools/ui-scripts/sheet-across-bends-edit.json
# Edit Feature on Sheet Cuts whose Across Bends name a contour roll's arc
# and a lofted flange's fold (mitcad#5915) through the real UI, the input
# script tools/ui-scripts/sheet-across-bends-edit.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/sheet-across-bends-edit.json).
# Editing each fills its Across Bends row with a face the body has and
# highlights it with no pick missing on the body, and OK unchanged keeps
# the cut's definition and the body.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-across-bends-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-across-bends-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-across-bends-edit.mitcad-ui
design=$work/sheet-across-bends-edit.mitcad
"$cli" run "$here/ui-scripts/sheet-across-bends-edit.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet across bends edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sheet Cut Across Bends: 1 face [face F3:side(c2) of F3.b0]' \
  "the edit loaded the roll's face of the arc"
ui_expect_log 'bends face F3:side(c2) of F3.b0' "the view highlighted the roll's face of the arc"
ui_expect_log 'Edited F6' "the roll's Sheet Cut was edited"
ui_expect_log 'bends face F11:lofted_front(' "the edit loaded and highlighted a front face of the lofted flange"
ui_expect_log 'Edited F14' "the lofted flange's Sheet Cut was edited"
ui_expect_log 'TestDriver: done' 'editing Sheet Cuts across a roll arc and a lofted fold kept them as they were'
ui_finish 'UI sheet across bends edit'
