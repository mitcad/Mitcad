#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: app/browser/BrowserController.cpp app/framework/NoteChart.cpp app/framework/NoteRow.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea tools/cli
# The Simulate workspace's nonlinear studies (mitcad#3279, app/COMMANDS.md "The
# Simulate workspace: nonlinear studies"), the input script
# tools/ui-scripts/simulate-nonlinear.mitcad-ui on a block with a material
# that has its elastic values and yield strength
# (tools/ui-scripts/simulate-nonlinear.json): New Study of the Type
# Nonlinear; Study Material, Fixed and Pressure; Plasticity (from the
# material, which has no curve: the Browser row's warning, mitcad#3354; then
# bilinear); Nonlinear Settings (two load steps); Check ready; Solve (meshed
# and solved in two steps); Results (the last step with the tensile
# strength, the equivalent plastic strain, Animate Steps); Convergence;
# Load–Displacement (drawn as a chart).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-nonlinear-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-nonlinear.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-nonlinear.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-nonlinear.json" --save "$WORK/simulate-nonlinear.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-nonlinear.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate nonlinear driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "nonlinear study, plasticity, settings, check, solve, results, convergence and load-displacement"
ui_finish "UI Simulate: nonlinear studies"
