#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model/src/document/simulation_topology.rs core/model-api/src/simulation.rs core/fea core/tetmesh tools/cli
# The Simulate workspace's topology studies (mitcad#3281, app/COMMANDS.md "The
# Simulate workspace: topology studies"), the input script
# tools/ui-scripts/simulate-topology.mitcad-ui on a block with a material
# that has its elastic values (tools/ui-scripts/simulate-topology.json):
# New Study of the Type Topology; Study Material, Fixed and Pressure;
# Topology Settings (40 % of the volume, 2 mm voxels, 30 iterations); Check
# ready; Solve (optimized, the shape checked as a body); Optimization
# History; Show Shape; Make Body.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-topology-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-simulate-topology.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-topology.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-topology.json" --save "$WORK/simulate-topology.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-topology.mitcad"
for _ in $(seq 1 2000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate topology driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "topology study, settings, check, solve, history, shape and body"

# The optimisation read and its shape made a body.
grep -qE '^Simulation topology of Topology1: (converged|iteration_limit), [0-9]+ iteration[(]s[)], volume [0-9.]+ %, check solved$' "$UI_LOG" ||
  ui_fail "the topology study was not optimized and checked"
echo "ok   a topology study optimized and its shape checked"
grep -qE '^Simulation topology body of Topology1: .+, [0-9]+ triangles$' "$UI_LOG" ||
  ui_fail "the optimized shape was not made a body"
echo "ok   the optimized shape made a body"
ui_finish "UI Simulate: topology studies"
