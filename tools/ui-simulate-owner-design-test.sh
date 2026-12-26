#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp core/model-api/src/simulation.rs
# check-all sources: core/model-api/src/simulation_report.rs core/fea/src/quality.rs
# check-all sources: tools/ui-scripts/simulate-owner-design.mitcad-ui tools/ui-scripts/simulate-owner-design.json
# An owner's design end to end in the Simulate workspace (mitcad#3352,
# mitcad#1335 section 16): one of the owner's own designs of the private
# test files (MITCAD_DESIGN_CORPUS, a path list; never committed), found by
# its content id (the first 8 hex digits of its SHA-256) and copied with its
# project's store (.mitcad/) into the test's own folder; mitcad-cli sets a
# static study of one of its bodies up (tools/ui-scripts/simulate-owner-design.json),
# and the input script tools/ui-scripts/simulate-owner-design.mitcad-ui
# checks it, solves it (the body meshed and solved), shows its results with
# the lowest and highest values marked, shows the mesh with its worst
# elements and saves the report. Skipped without the design.
#
# Nothing is clicked in the 3D view, so the places a click would pick are not
# searched (MITCAD_LOG_PICKS_ONLY): Results takes probes on the bodies, and
# trying every face of the design took 5 to 8 s (mitcad#6544). The solve's
# stages and the parts of its meshing of 1 s or more are printed
# (MITCAD_SOLVE_STAGES, MITCAD_MESH_STAGES), with the mesh's size.
#
# The lid's elements are 3 mm at the smallest (mitcad#7015): what this test
# checks, the workspace's steps, is the same on any mesh, and at 1 mm the
# solve alone took 70 to 90 s, 145 to 207 s on a busy machine.
# cli.simulate_owner_design meshes and solves the same lid at 1 mm.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-owner-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
design_id=025aacdc
# Its size: only files of it are hashed.
design_bytes=139935
design=""
IFS=: read -r -a folders <<< "${MITCAD_DESIGN_CORPUS:-}"
for folder in "${folders[@]}"; do
  [ -d "$folder" ] || continue
  while IFS= read -r -d '' candidate; do
    if [ "$(sha256sum "$candidate" | cut -c1-8)" = "$design_id" ]; then
      design=$candidate
      break 2
    fi
  done < <(find "$folder" -name '*.mitcad' -type f -size "${design_bytes}c" -not -path '*/.mitcad/*' -print0 2> /dev/null)
done
if [ -z "$design" ]; then
  echo "skip: the owner's design $design_id of the private test files (MITCAD_DESIGN_CORPUS) is not here"
  exit 0
fi
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-simulate-owner-design.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_LOG_PICKS_ONLY='^no item$' MITCAD_MESH_STAGES=1 MITCAD_SOLVE_STAGES=1
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-owner-design.mitcad-ui
# The design and its project's store in the test's folder: the run writes
# nothing next to the private test files.
mkdir -p "$work/project"
store=$(dirname "$design")/.mitcad
[ -d "$store" ] && cp -R "$store" "$work/project/.mitcad"
cp "$design" "$work/project/design.mitcad"
"$CLI" run "$here/ui-scripts/simulate-owner-design.json" --open "$work/project/design.mitcad" \
  --save "$work/project/study.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
UI_WINDOW_WAIT=180 ui_start_app --ui=qt --no-mcp --open "$work/project/study.mitcad"
# Longer than the script's own wait for its solve (1200 s).
for _ in $(seq 1 6750); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
grep -E '^(mesh|solve) stage: .* [1-9][0-9]*[.][0-9] s$' "$UI_LOG"
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate owner design driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the owner's design checked, solved, its results, mesh and report shown"
grep -qE '^Simulation solved Lid: 1 load case[(]s[)], solved$' "$UI_LOG" ||
  ui_fail "Solve did not mesh and solve the owner's design"
echo "ok   the owner's design meshed and solved"
grep -oE "[0-9]+ nodes, [0-9]+ quadratic tetrahedra; the solver's unknowns: [0-9]+, solved on [^<.]+" "$work/lid-report.html"
grep -q '<h1>Lid: simulation report</h1>' "$work/lid-report.html" ||
  ui_fail "the report has no title"
grep -q 'data:image/png;base64,' "$work/lid-report.html" ||
  ui_fail "the report has no picture of the view"
echo "ok   the report written with its picture"
ui_finish "UI Simulate: an owner's design end to end"
