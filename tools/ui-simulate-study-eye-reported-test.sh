#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulate.cpp app/simulate/MainWindowSimulateEyes.cpp app/simulate/MainWindowSimulateMesh.cpp
# check-all sources: app/simulate/MainWindowSimulateReport.cpp core/model/src/document/simulation.rs core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-study-eye-reported.mitcad-ui
# check-all sources: tools/ui-scripts/simulate-nonlinear-progress-reported.json
# The eye of an unsolved study on the reported design of GitHub
# mitcad/Mitcad#1953 (mitcad#6969), when the private test files have it
# (MITCAD_MITCAD_REPORTED, github-1953/; never committed; its archive and
# design found by their content ids, the test skipped without them): turned
# off while the study was meshed or being solved, it did not come on again.
# mitcad-cli gives the study a coarser mesh
# (tools/ui-scripts/simulate-nonlinear-progress-reported.json, the same design
# as in GitHub mitcad/Mitcad#1947); then the input script
# tools/ui-scripts/simulate-study-eye-reported.mitcad-ui makes the mesh, turns
# the eye off and on before the solve and during it, and cancels the solve.
#
# Runs headless on Xvfb (see ui-test-lib.sh). The files are unpacked into
# build/ui-simulate-study-eye-reported.
# Usage: tools/ui-simulate-study-eye-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

folder="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-1953"
archive=""
for candidate in "$folder"/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = a0d583e6 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1953)"
  echo "PASS: UI Simulate: the eye of the reported unsolved study (skipped)"
  exit 0
fi

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-simulate-study-eye-reported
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
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-study-eye-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/reported-study.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the study eye driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the mesh back by the study's eye, before the solve and during it"
ui_finish "UI Simulate: the eye of the reported unsolved study"
