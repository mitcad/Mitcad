#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/framework/CommandPanel.cpp
# check-all sources: core/fea/src/nonlinear.rs core/fea/src/kept_steps.rs core/fea/src/control.rs core/model/src/simulation/live_steps.rs
# check-all sources: core/model/src/document/simulation.rs core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-steps-so-far.mitcad-ui tools/ui-scripts/simulate-steps-so-far.json
# A study's eye before its first solve, and a nonlinear study's load steps
# while it is solved (mitcad#6969, app/command-notes/simulation-steps-so-far.md):
# the input script tools/ui-scripts/simulate-steps-so-far.mitcad-ui on a block
# with three nonlinear studies (tools/ui-scripts/simulate-steps-so-far.json):
# the eye of a meshed study, off and on, before and during its solve; the
# last kept step marked with its share of the load, in the view and in
# Results, whose Load (%) reaches the kept steps; Cancel Solve; the final
# results in their place.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-steps-so-far-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-steps-so-far.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-steps-so-far.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-steps-so-far.json" --save "$WORK/steps-so-far.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/steps-so-far.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
# How the solves went: how often the view followed the steps.
grep -E '^Simulation (load steps so far|solve |solved |steps of )' "$UI_LOG" | sed 's/^/note: /' | tail -40
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the load steps so far driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the load steps so far driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' \
  "a meshed study's eye before and during its solve, the load steps kept so far in the view and in Results, the final results"
ui_finish "UI Simulate: a nonlinear study's load steps while it is solved"
