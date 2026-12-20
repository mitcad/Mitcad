#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/drafting-ribbon.mitcad-ui tools/ui-scripts/drafting-ribbon.json
# The Model tab's ribbon of 2D drafting (mitcad#5348) through the real UI,
# the shared input script tools/ui-scripts/drafting-ribbon.mitcad-ui (also
# run by tools/ui-windows-drafting-ribbon-test.ps1 and
# tools/ui-macos-drafting-ribbon-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-ribbon.json: Drawing1, its model space
# empty): the Model tab shows the Drafting tab with its groups, Line and
# Rectangle draw from their buttons by picks, and a sheet's tab brings the
# Drawing tab back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-ribbon-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-ribbon.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-ribbon.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-ribbon.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting ribbon driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Ribbon groups of DRAFTING: CLOSE DRAWING, DRAW, MODIFY, ANNOTATE, LAYERS, BLOCKS' "the Model tab's ribbon shows its groups"
ui_expect_log 'Drafting command from the toolbar: line' "Line's button started the command"
ui_expect_log 'Drafting command from the toolbar: rectangle' "Rectangle's button started the command"
ui_expect_log 'TestDriver: done' "the line and the rectangle were drawn and the sheet's ribbon came back"
ui_finish "UI drawing Model tab's ribbon"
