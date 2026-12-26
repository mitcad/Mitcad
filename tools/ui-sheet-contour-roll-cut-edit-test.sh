#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-roll-cut-edit.mitcad-ui tools/ui-scripts/sheet-contour-roll-cut-edit.json
# Edit Feature on sheet features whose panel a contour roll or a copy holds
# (mitcad#5908) through the real UI, the input script
# tools/ui-scripts/sheet-contour-roll-cut-edit.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-contour-roll-cut-edit.json): a
# Sheet Cut on a contour roll's panel and a Fold on the panel of a mirror's
# copy of a flat sheet. Editing each fills its Face row with a face the
# body has and highlights it with no pick missing on the body, and OK
# unchanged keeps the feature's definition and the body.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-roll-cut-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-contour-roll-cut-edit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-roll-cut-edit.mitcad-ui
design=$work/sheet-contour-roll-cut-edit.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-roll-cut-edit.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet contour roll cut edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sheet Cut Face: 1 face [face F3:side(c1) of F3.b0]' \
  "the edit loaded a face of the roll's body"
ui_expect_log 'stationary face F3:side(c1) of F3.b0' "the view highlighted the roll's face"
ui_expect_log 'Edited F6' "the roll's Sheet Cut was edited"
ui_expect_log 'Fold input picks highlighted: face face F9:inst1(F8:sheet_front(0)) of F9.b0' \
  "the edit loaded and highlighted the copy's face"
ui_expect_log 'Edited F11' "the copy's Fold was edited"
ui_expect_log 'TestDriver: done' 'editing sheet features on a roll and on a copy kept them as they were'
ui_finish 'UI sheet contour roll cut edit'
