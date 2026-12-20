#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/model-api/src/drafting_line.rs core/drafting/src/select core/drafting/src/select.rs core/drafting/src/grips core/drafting/src/grips.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-selection.mitcad-ui tools/ui-scripts/drafting-selection.json
# 2D drafting selection and grips (mitcad#4739) through the real UI, the
# shared input script tools/ui-scripts/drafting-selection.mitcad-ui (also
# run by tools/ui-windows-drafting-selection-test.ps1 and
# tools/ui-macos-drafting-selection-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-selection.json: Drawing1 with three
# lines in its model space): in the Model tab's drawing area a window
# selects the lines wholly inside it, a crossing the line it touches in
# their place, and a press on that line's end grip with 5 typed stretches
# the end 5 towards the pointer.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-selection-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-selection.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-selection.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-selection.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting selection driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting selection: 2 selected by window, window found 2' 'the window selected the lines inside it'
ui_expect_log 'Drafting selection: 1 selected by window, crossing found 1' 'the crossing selected the line it touches'
ui_expect_log 'Drafting grip edit at 60,40 (end)' 'the end grip started Grip Edit'
ui_expect_log 'Grip Edit in the model space of Drawing1' 'the typed distance stretched the end'
ui_expect_log 'TestDriver: done' 'the drawing area selected and stretched'
ui_finish 'UI drafting selection'
