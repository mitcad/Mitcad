#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/BrowserEyeSwipe.cpp
# check-all sources: app/MainWindowStart.cpp app/framework/Ribbon.cpp core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-result-eyes.mitcad-ui tools/ui-scripts/simulate-result-eyes.json
# The studies' Show eyes and the results that follow the current study
# (mitcad#5924, app/COMMANDS.md "Simulation results: a Show eye on each
# study"): the input script tools/ui-scripts/simulate-result-eyes.mitcad-ui
# in the Floating and the Docked layout on a block with a static, a thermal
# and a modal study (tools/ui-scripts/simulate-result-eyes.json): the static
# and the thermal study solved; each study's eye showing its results and its
# tab, one eye on at a time; the results following the tabs (Static,
# Thermal, Static; the unsolved study's tab showing nothing); Hide Results
# turning the eye and the switch off; the unsolved study's eye saying so; a
# deleted study's name on a new one, which has no results, and Undo bringing
# the first one back with its own (mitcad#7414).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-result-eyes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-result-eyes.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-result-eyes.mitcad-ui
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/result-eyes-$1.mitcad"
  echo "--- $chrome"
  "$CLI" run "$here/ui-scripts/simulate-result-eyes.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the study eyes driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the study eyes driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: two solved studies' eyes, one at a time, the results following the tabs, Hide Results, an unsolved study's eye"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: the studies' Show eyes in both layouts"
