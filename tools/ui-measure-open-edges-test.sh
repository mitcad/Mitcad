#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/CommandSession.cpp app/framework/Command.cpp
# check-all sources: app/framework/Selection.cpp app/framework/OpeningEdges.cpp app/framework/SelectionCardReads.cpp
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp core/model-api/src/analysis.rs
# check-all sources: core/model/src/features/sheet_edges.rs geometry/src/edge_copies.cpp tools/cli
# check-all sources: tools/ui-scripts/measure-open-edges.mitcad-ui tools/ui-scripts/measure-open-edges.json
# Measure picks and measures single open edges of surface bodies
# (mitcad#6374, GitHub mitcad/Mitcad#1902) through the real UI: the input
# script tools/ui-scripts/measure-open-edges.mitcad-ui on the design
# mitcad-cli makes of tools/ui-scripts/measure-open-edges.json (an open box
# and an open tube): one open edge with its length, against a second pick,
# several added up, and the selection card's length of one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-open-edges-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measure-open-edges
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-open-edges.mitcad-ui
"$cli" run "$here/ui-scripts/measure-open-edges.json" --save "$work/open-edges.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/open-edges.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Measure open edges driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Measure open edges driver failed: $(grep -E 'TestDriver|^Panel Measure result|^Measure( |:)|^Idle card' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'open edges picked and measured alone, in a pair, added up and on the selection card'
ui_finish 'UI Measure on open edges of surface bodies'
