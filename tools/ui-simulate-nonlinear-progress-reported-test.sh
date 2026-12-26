#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulate.cpp app/simulate/NonlinearSteps.cpp
# check-all sources: core/fea/src/nonlinear.rs core/fea/src/control.rs core/model/src/document/simulation.rs
# check-all sources: core/fea/src/solver.rs core/fea/src/parallel.rs
# check-all sources: core/model-api/src/simulation.rs tools/ui-scripts/simulate-nonlinear-progress-reported.mitcad-ui
# check-all sources: tools/ui-scripts/simulate-nonlinear-progress-reported.json
# The progress of a nonlinear solve on the reported design of GitHub
# mitcad/Mitcad#1947 (mitcad#6789), when the private test files have it
# (MITCAD_MITCAD_REPORTED, github-1947/; never committed; its archive and
# design found by their content ids, the test skipped without them): a lattice
# pressed together in 100 load steps, whose status line went between "solving
# 0%" and "factorizing 0%" or "100%". mitcad-cli gives the study a coarser mesh
# (tools/ui-scripts/simulate-nonlinear-progress-reported.json: the reporter's
# takes minutes for its first load step); then the input script
# tools/ui-scripts/simulate-nonlinear-progress-reported.mitcad-ui solves it
# until its first increment has converged and cancels it: the status line says
# the step, the load and the iteration, and the session log has each increment.
# The increments are printed: how the first load step goes, and what the time
# of each and of the meshing went into (MITCAD_SOLVE_STAGES, MITCAD_MESH_STAGES,
# mitcad#7009): the solve is most of the test. Nothing is clicked in the 3D
# view, so the places a click would pick are not searched
# (MITCAD_LOG_PICKS_ONLY).
#
# Runs headless on Xvfb (see ui-test-lib.sh). The files are unpacked into
# build/ui-simulate-nonlinear-progress-reported.
# Usage: tools/ui-simulate-nonlinear-progress-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

folder="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-1947"
archive=""
for candidate in "$folder"/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 6cec95b3 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1947)"
  echo "PASS: UI Simulate: the progress of the reported nonlinear solve (skipped)"
  exit 0
fi

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-simulate-nonlinear-progress-reported
mkdir -p "$work/reported"
# Without the lock of a run stopped while the design was open.
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 09d9a691 ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || { ui_fail 'the reported archive holds no design 09d9a691'; exit 1; }
"$CLI" run "$here/ui-scripts/simulate-nonlinear-progress-reported.json" --open "$design" \
  --save "$work/reported-study.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_LOG_PICKS_ONLY='^no item$' MITCAD_MESH_STAGES=1 MITCAD_SOLVE_STAGES=1
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-nonlinear-progress-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/reported-study.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
# How the first load step goes: from, to, iterations and halvings.
grep -E '^Simulation (increment|solve) |^solve stage: |^mesh stage: .* [1-9][0-9]*[.][0-9] s$' "$UI_LOG" |
  sed 's/^/note: /' | head -60
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Simulate nonlinear progress driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the step, the load and the iteration in the status line, each increment in the log, the solve canceled"
ui_finish "UI Simulate: the progress of the reported nonlinear solve"
