#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/CommandSearchRank.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation_fatigue.rs core/model-api/src/simulation_fatigue.rs
# check-all sources: core/model-api/src/simulation_vibration.rs core/fea/src/modal
# check-all sources: tools/ui-scripts/simulate-vibration.mitcad-ui tools/ui-scripts/simulate-vibration.json
# The Simulate workspace's vibration studies (mitcad#6852, app/COMMANDS.md
# "The Simulate workspace: vibration studies"), the input script
# tools/ui-scripts/simulate-vibration.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-vibration.json: the Vibration tab, a
# study made and set up in the panels (material, Fixed, Shaking, Frequencies
# and Damping, mesh), Check, Solve, Vibration Results with the largest
# stress, the peaks named by mode, a picked point's curves and the shape
# played with its phase, a fatigue study of its stress, the supports shaken
# at random, and the commands found by the field's names of the study.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-vibration-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-vibration
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-vibration.mitcad-ui
# No multisampling, a 10 ms tick and a 60 ms settle after an input, in place
# of 50 and 250 ms, as tools/ui-simulate-airflow-test.sh (mitcad#7340): the
# script reads the log and the panels, never the view's pixels, and waits for
# what each step shows, not for a time. On the slower pace the pauses alone
# took most of the test.
export MITCAD_VIEWPORT_AA=off MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
"$CLI" run "$here/ui-scripts/simulate-vibration.json" --save "$WORK/simulate-vibration.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-vibration-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-vibration.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$design"
  for _ in $(seq 1 1000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the vibration driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the vibration driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the panels, the largest stress, the curves named by mode, the played shape, its fatigue and a random shaking"
  # (Fixed text, not a pattern; the driver's own trace of its patterns has no such line.)
  ui_expect_log ' Hz, a natural frequency (mode 1): ' "$chrome: the arm's first mode"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: vibration studies in both layouts"
