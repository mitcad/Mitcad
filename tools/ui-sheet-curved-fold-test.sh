#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp core/model/src/features/sheet_folded.rs core/model/src/sheet geometry/src/exact_body.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sheet-curved-fold.mitcad-ui tools/ui-scripts/sheet-curved-fold.json
# Fold along a curved line (mitcad#6787) through the real UI: the input
# script tools/ui-scripts/sheet-curved-fold.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-curved-fold.json). A line, an arc
# and a line picked as the Bend Line of a board sheet fold it, previewed and
# edited; a metal sheet's arc is refused in words.
#
# Its design is written over the one of the run before, in the build folder.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-curved-fold-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-sheet-curved-fold
mkdir -p "$work"
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-curved-fold.mitcad-ui
design=$work/sheet-curved-fold.mitcad
"$cli" run "$here/ui-scripts/sheet-curved-fold.json" --save "$design" --force || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet-curved-fold driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added fold along a curved line, angle 60 deg' 'the chain folded the board sheet'
ui_expect_log 'Panel Fold error: .*A press brake folds along straight lines only' 'metal refused in words'
ui_expect_log 'TestDriver: done' 'Fold along a curved line: every step of the script'
ui_finish 'UI sheet-curved-fold'
