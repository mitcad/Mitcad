#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/resources/layout/default.json core/model-api/src/simulation.rs core/model/src/simulation/conditions.rs core/model/src/document/simulation_conditions.rs
# check-all sources: tools/ui-scripts/simulate-conditions.mitcad-ui tools/ui-scripts/simulate-conditions.json
# Elastic Support, Point Mass, a pressure's liquid and a load's area
# (mitcad#6151, app/COMMANDS.md "The Simulate workspace: elastic supports,
# point masses, liquids and areas"): the input script
# tools/ui-scripts/simulate-conditions.mitcad-ui in the Floating and the
# Docked layout on a steel block with a circle sketched on its top
# (tools/ui-scripts/simulate-conditions.json): each set in its panel, drawn,
# checked, solved and opened again from its Browser row.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-conditions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-conditions.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-conditions.mitcad-ui
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/conditions-$1.mitcad"
  echo "--- $chrome"
  "$CLI" run "$here/ui-scripts/simulate-conditions.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the conditions driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the conditions driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: an elastic support, a force on a sketch's area, a point mass and a liquid set, solved and edited"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: elastic supports, point masses, liquids and areas in both layouts"
