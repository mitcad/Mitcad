#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# check-all sources: tools/ui-scripts/sheet-lofted-flange-cut.mitcad-ui tools/ui-scripts/sheet-lofted-flange-cut.json
# Sheet Cut and Flat Pattern on a lofted flange's face (mitcad#5356, GitHub
# #1720) through the real UI, the input script
# tools/ui-scripts/sheet-lofted-flange-cut.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-lofted-flange-cut.json): a face of
# the press brake transition is taken as Sheet Cut's Face, the cut is made
# from its panel, and the Flat Pattern takes a face of it as its Fixed Face.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-lofted-flange-cut-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-lofted-flange-cut.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-lofted-flange-cut.mitcad-ui
design=$work/sheet-lofted-flange-cut.mitcad
"$cli" run "$here/ui-scripts/sheet-lofted-flange-cut.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet lofted flange cut driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sheet Cut Face: 1 face' 'a face of the transition was taken as the Face'
ui_expect_log 'Added Sheet Cut as F8' 'the cut was made from the transition'
ui_expect_log 'Flat Pattern Fixed Face: 1 ' 'a face of the transition was taken as the Fixed Face'
ui_expect_log 'TestDriver: done' 'Sheet Cut and Flat Pattern picked a face of the transition'
ui_finish 'UI sheet lofted flange cut'
