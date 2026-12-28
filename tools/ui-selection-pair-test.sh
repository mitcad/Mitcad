#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/SelectionPair.cpp app/framework/SelectionPair.hpp
# check-all sources: app/framework/SelectionCardReads.cpp app/framework/LengthUnits.cpp app/commands/InspectCommands.cpp
# check-all sources: core/model-api/src/analysis.rs core/model-api/src/measure_sketch_picks.rs core/model-leaves/src/measure_axes.rs
# check-all sources: tools/cli tools/ui-scripts/selection-pair.mitcad-ui
# The selection card's values between two selected items (mitcad#6968,
# MitCad Cloud feedback report 2527) through the real UI: the input script
# tools/ui-scripts/selection-pair.mitcad-ui on the design mitcad-cli makes
# of tools/cli/tests/measure_sketch_picks_6968.json: two edges, an edge and
# a vertex, two vertices, two holes' rims, two faces and two sketch lines
# selected with no command, their values compared with Measure's, in the
# Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-pair-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-selection-pair${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/selection-pair.mitcad-ui
"$cli" run "$here/cli/tests/measure_sketch_picks_6968.json" --save "$work/pairs.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$work/pairs.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the selection pair driver timed out ($chrome)"
  wait "$UI_RUNNER" ||
    ui_fail "the selection pair driver failed ($chrome): $(grep -E 'TestDriver|^Panel Measure result|^Selected|^Idle card' "$UI_LOG" | tail -12)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the card shows what lies between two picks, as Measure does ($chrome)"
done
ui_finish 'UI selection card between two picks'
