#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/modify.rs core/drafting/src/transform.rs
# check-all sources: tools/ui-scripts/drafting-modify.mitcad-ui tools/ui-scripts/drafting-modify.json
# The 2D drafting modify commands (mitcad#4741) through the real UI, the
# shared input script tools/ui-scripts/drafting-modify.mitcad-ui (also run
# by tools/ui-windows-drafting-modify-test.ps1 and
# tools/ui-macos-drafting-modify-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-modify.json: Drawing1 with one A3 sheet,
# a line and a circle in its paper space): Move and Rotate of the line
# selected by a click on the sheet, a polar Array of the circle, each one
# undo step, and the sheet's picture with the ink where they now lie.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-modify-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-modify.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-modify.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-modify.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting modify driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"undo":"Move in the paper space of Sheet1 of Drawing1"' 'Move ended as one undo step'
ui_expect_log '"undo":"Rotate in the paper space of Sheet1 of Drawing1"' 'Rotate ended as one undo step'
ui_expect_log '"undo":"Array in the paper space of Sheet1 of Drawing1"' 'the polar Array ended as one undo step'
ui_expect_log 'TestDriver: done' 'the sheet shows the modified entities'
ui_finish 'UI drafting modify'
