#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea tools/cli
# The Simulate workspace's thermal studies (mitcad#3277, app/COMMANDS.md "The
# Simulate workspace"), the input script tools/ui-scripts/simulate-thermal.mitcad-ui
# on a block with a material that has its conduction and expansion values
# (tools/ui-scripts/simulate-thermal.json): New Study of the Type Thermal;
# Temperature, Convection and Heat Generation; Check (the built-in steel
# lacks the conductivity); Study Material; Check ready; Solve (meshed and
# solved); Results (the temperatures in °C, kept);
# the Browser's rows of the conditions (one opened in its panel, one
# deleted and back on Undo); a thermal stress study taking the thermal
# study's temperatures, ready.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-thermal-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-simulate-thermal.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-thermal.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-thermal.json" --save "$WORK/simulate-thermal.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-thermal.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate thermal driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "thermal study, conditions, material, check, solve, results, the Browser's rows and a thermal stress study"

# What the checks said, in words.
grep -qE '^Simulation check Thermal1: body Body1: thermal conductivity not given for Plain iron$' "$UI_LOG" ||
  ui_fail "a thermal study's check did not ask for the conductivity"
echo "ok   a thermal study asks for the conductivity"
grep -qE '^Simulation check ThermalStress1: ready$' "$UI_LOG" ||
  ui_fail "the thermal stress study taking the thermal study's temperatures is not ready"
echo "ok   a thermal stress study takes a thermal study's temperatures"
ui_finish "UI Simulate: thermal studies"
