#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/features core/model-leaves/src/features core/model-api/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-flange-sizes.mitcad-ui tools/ui-scripts/sheet-flange-sizes.json
# Flange's sizes as dimensions in the view (mitcad#3717, cloud report
# #1351) through the real UI, the input script
# tools/ui-scripts/sheet-flange-sizes.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-flange-sizes.json): the reported flange
# (Inside, -90 degrees, Inner Length 15, offsets 0 and 20, a Round relief
# 12 x 25 on a 3 mm sheet with a 1 mm bend radius) edited shows its Angle,
# Length, Start Offset, End Offset, Relief Width and Relief Depth with
# their values where each is measured (Relief Depth from the bend's start
# line 4 mm in from the edge to the tip 25 mm further), and the dimensions
# follow the panel's changed Relief Depth and Length.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-flange-sizes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-flange-sizes.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-flange-sizes.mitcad-ui
design=$work/sheet-flange-sizes.mitcad
"$cli" run "$here/ui-scripts/sheet-flange-sizes.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet flange sizes driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Editing F4 with Flange' 'the flange opened in Flange'
ui_expect_log 'TestDriver: done' 'the six sizes shown where measured, following the panel'"'"'s values'
ui_finish 'UI sheet flange sizes'
