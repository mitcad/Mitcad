#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/framework/ResultRows.cpp app/OcctViewer.cpp app/MainWindowMeasureHistory.cpp tools/cli
# check-all sources: tools/ui-scripts/measure-chain.mitcad-ui tools/ui-scripts/measure-edge-total.json
# Measure's reset by a click on empty space and its chain by Ctrl + click
# (mitcad#5069, MitCad Cloud report 1951) through the real UI: the input
# script tools/ui-scripts/measure-chain.mitcad-ui on the design mitcad-cli
# makes of tools/ui-scripts/measure-edge-total.json. With two picks, Ctrl +
# click makes Selection 2 the new Selection 1 and the clicked item the new
# Selection 2 (vertices with their Δx, Δy and Δz from the former Selection
# 2, edges, faces, bodies, Points on Faces), each a History row; a click on
# empty space clears the picks, the History keeping its rows; Ctrl + click
# with Selection 2 empty still adds edges to Selection 1 (mitcad#4419);
# Measure over Fillet does the same and brings Fillet back on Close.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-chain-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measure-chain
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-chain.mitcad-ui
"$cli" run "$here/ui-scripts/measure-edge-total.json" --save "$work/chain.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/chain.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Measure chain driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Measure chain driver failed: $(grep -E 'TestDriver|^Panel Measure result|^Measure( |:)' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'a click on empty space clears the picks, Ctrl + click chains the measurements'
ui_finish 'UI Measure chain and reset'
