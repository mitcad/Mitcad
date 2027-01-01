#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulate.cpp app/simulate/MainWindowSimulateMesh.cpp
# check-all sources: core/fea/src core/gpu/src core/tetmesh/src core/model/src/document/simulation.rs
# check-all sources: core/model/src/simulation/convergence.rs core/model/src/simulation/problem.rs
# check-all sources: tools/ui-scripts/simulate-solver-preparation-reported.mitcad-ui
# The replay of MitCad Cloud report #2614 (mitcad#7364), when the private
# test files have its design (MITCAD_MITCAD_REPORTED, cloud-2614/; never
# committed; the design, or the archive that holds it, found by its content
# id; without the folder the test exits 77, which the check counts as
# skipped, and it fails when the folder has neither): the solve whose
# solver's preparation the program ended in, with the study's mesh sizes
# edited while it meshed
# (tools/ui-scripts/simulate-solver-preparation-reported.mitcad-ui).
# mitcad-cli first gives the study the sizes and the convergence that solve
# was started with; the design was saved with the edited ones. It meshes for
# minutes, so it is run twice a day (tools/test-categories.tsv).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-solver-preparation-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
work=$UI_CACHE/ui-simulate-solver-preparation-reported
mkdir -p "$work/unpacked"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: in the reporter's archive (7b04f4ec), or filed unpacked.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2614"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 7b04f4ec ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 1a46b889 ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 7b04f4ec nor the design 1a46b889"
fi
if [ -z "$design" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-2614)"
  exit 77
fi
cat > "$work/started-with.json" << 'JSON'
[{"cmd": "edit_simulation_study", "name": "Static1",
  "mesh": {"max_size": 500, "curvature": 10, "growth": 1.3},
  "convergence": {"refinement": "global", "watch": "max_von_mises", "tolerance": 0.02, "max_solves": 5}}]
JSON
"$CLI" run "$work/started-with.json" --open "$design" --save "$work/reported.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_SIMULATION_CACHE=$work/simulation-cache
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-solver-preparation-reported.mitcad-ui
# How long each part of the meshing and of the solves took.
export MITCAD_MESH_STAGES=1 MITCAD_SOLVE_STAGES=1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/reported.mitcad"
# The script waits up to 1500 s for the first mesh.
deadline=$((SECONDS + 3300 * TIME_SCALE))
while kill -0 "$UI_RUNNER" 2> /dev/null && [ "$SECONDS" -lt "$deadline" ]; do
  sleep 0.2
done
# What was solved, printed also of a run that failed.
grep '^Simulation system of ' "$UI_LOG" 2> /dev/null || echo 'Simulation system: none was logged'
grep -E '^(mesh|solve) stage: ' "$UI_LOG" 2> /dev/null || echo 'mesh stage: none was printed'
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the replay driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the replay driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the reported solve went through its preparation, the edited study was kept and solved'
ui_finish 'UI Simulate: the solve the program ended in'
