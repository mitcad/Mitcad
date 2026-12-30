#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/commands/InfillZonesCommands.cpp app/browser/BrowserPanel.cpp app/resources/layout/default.json
# check-all sources: app/view/SimulationResultsOverlay.cpp core/fea/src/topology/infill.rs core/3mf core/model/src/simulation
# check-all sources: core/model/src/document/infill_zones.rs core/model/src/features/infill_zones.rs core/model/src/print_files/infill_zones.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_printed.rs tools/cli
# check-all sources: tools/ui-scripts/simulate-optimize-infill.mitcad-ui tools/ui-scripts/simulate-optimize-infill.json tools/ui-scripts/infill-zones-verify.py
# Optimize Infill in the Simulate workspace (mitcad#6068, app/COMMANDS.md
# "The Simulate workspace: Optimize Infill"), the input script
# tools/ui-scripts/simulate-optimize-infill.mitcad-ui in the Floating and
# the Docked layout on a block with a print strength study
# (tools/ui-scripts/simulate-optimize-infill.json): Optimize Infill set up
# and solved with 2 and 3 wall loops, the zones in Results and its legend,
# Use in Print Settings in one undo step, the Infill Zones row under the
# body and its panel, and a 3MF for PrusaSlicer whose modifier volumes
# tools/ui-scripts/infill-zones-verify.py reads.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-optimize-infill-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-optimize-infill.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-optimize-infill.mitcad-ui
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-optimize-infill-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  "$CLI" run "$here/ui-scripts/simulate-optimize-infill.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 2000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the Optimize Infill driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the Optimize Infill driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: Optimize Infill, the zones in Results, Use in Print Settings, Infill Zones and the 3MF"
  python3 -I "$here/ui-scripts/infill-zones-verify.py" "$WORK/zones-$chrome.3mf" ||
    ui_fail "$chrome: the 3MF has no infill zones"
  echo "ok   $chrome: the 3MF has the zones as modifier volumes"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: Optimize Infill in both layouts"
