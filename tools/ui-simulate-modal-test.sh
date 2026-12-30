#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea tools/cli
# Modal and buckling studies in the Simulate workspace (mitcad#3276, app/COMMANDS.md
# "The Simulate workspace", "Modal and buckling studies"), the input script
# tools/ui-scripts/simulate-modal.mitcad-ui on a block with a material that
# has its elastic values and density (tools/ui-scripts/simulate-modal.json):
# New Study with the Type Modal, ready without supports; Study Settings;
# Solve, the modes read from the log (six rigid ones, then the first
# bending mode, its frequency checked); Results with Animate; a buckling
# study checked, supported, loaded and solved.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-modal-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-modal.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-modal.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-modal.json" --save "$WORK/simulate-modal.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-modal.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate modal driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "modal study, settings, solve, modes, animation and a buckling study"

# The free block's first bending mode: Euler-Bernoulli's free-free beam,
# 100 long and 10 high, bending across its height, is at 5.3 kHz; the
# block is thick (shear and rotary inertia lower it), so 4 to 5.6 kHz.
line=$(grep -E '^Simulation modes of Modal1: ' "$UI_LOG" | tail -n 1)
seventh=$(printf '%s\n' "$line" | sed -E 's/.*Mode 7: ([0-9.e+]+) Hz.*/\1/')
awk -v f="$seventh" 'BEGIN { exit !(f + 0 >= 4000 && f + 0 <= 5600) }' ||
  ui_fail "the free block's first bending mode is at $seventh Hz, not 4 to 5.6 kHz"
echo "ok   the first bending mode at $seventh Hz"
ui_finish "UI Simulate: modal and buckling studies"
