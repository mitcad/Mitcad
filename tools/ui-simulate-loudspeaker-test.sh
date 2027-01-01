#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateLoudspeaker.cpp app/simulate/MainWindowSimulateLoudspeakerDriver.cpp
# check-all sources: app/simulate/MainWindowSimulateLoudspeakerCrossover.cpp app/simulate/MainWindowSimulateLoudspeakerResults.cpp
# check-all sources: app/simulate/LoudspeakerText.cpp app/simulate/FlowStudyPanels.cpp app/view/SimulationResultsOverlay.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model-api/src/simulation_loudspeaker.rs core/acoustics
# check-all sources: tools/ui-scripts/simulate-loudspeaker.mitcad-ui tools/ui-scripts/simulate-loudspeaker.json
# check-all alone: Box Response follows a changed parameter in under 500 ms
# The Simulate workspace's loudspeaker studies (mitcad#7998,
# app/command-notes/simulate-loudspeaker.md), the input script
# tools/ui-scripts/simulate-loudspeaker.mitcad-ui in the Floating and the
# Docked layout, in a window 1024 wide, on
# tools/ui-scripts/simulate-loudspeaker.json: from New Study over the drivers,
# the box, the settings, a solve stopped and gone on with, and each page of
# the results to the crossover, its fit and its parts; Box Response follows a
# changed parameter within half a second. One start of the application a
# layout, with --experimental: the studies are an unfinished feature
# (docs/experimental.md).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-loudspeaker-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-loudspeaker
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-loudspeaker.mitcad-ui
"$CLI" --experimental run "$here/ui-scripts/simulate-loudspeaker.json" --save "$WORK/simulate-loudspeaker.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-loudspeaker-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-loudspeaker.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --experimental --chrome="$chrome" --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the loudspeaker driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the loudspeaker driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the drivers, the box, a solve stopped and gone on with, each page of the results, the crossover and its fit"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: loudspeaker studies in both layouts"
