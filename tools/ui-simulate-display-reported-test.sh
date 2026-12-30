#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulate.cpp app/simulate/MainWindowSimulateReport.cpp app/simulate/MainWindowSimulateEyes.cpp
# check-all sources: app/simulate/SimulationResults.cpp app/view/SimulationResultsOverlay.cpp app/framework/CommandRegistry.cpp
# check-all sources: core/model/src/simulation/glyph_places.rs core/model/src/simulation/glyphs.rs core/fea/src/surface_lines.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_overlays.rs
# check-all sources: tools/ui-scripts/simulate-display-reported.mitcad-ui tools/ui-scripts/simulate-display-reported.json
# How a study shows its supports, results and mesh (mitcad#6725) through the
# real UI, on the reported design of cloud report 2455 when the private test
# files have it (MITCAD_MITCAD_REPORTED, cloud-2455/; never committed; its
# archive and design found by their content ids, the test skipped without
# them). First mitcad-cli reads where the support's symbols stand
# (tools/ui-scripts/simulate-display-reported.json): the held face's four
# corners and its middle. Then the input script
# tools/ui-scripts/simulate-display-reported.mitcad-ui: Solve; Results in
# Blue to Violet as nothing else was chosen and in Traffic Palette, on the
# bodies and in the legend; the grid at its suited and at a typed size;
# Show Mesh and Hide Mesh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-display-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2455/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = e69436d4 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2455)"
  echo "PASS: UI Simulate: how a study is shown on the reported design (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-simulate-display-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = dbe2b183 ] && { design=$candidate; break; }
done < <(find "$work/reported" -type f -name '*.mitcad' | sort)
[ -n "$design" ] || { ui_fail 'the reported archive holds no design dbe2b183'; exit 1; }
"$cli" run "$here/ui-scripts/simulate-display-reported.json" --open "$design" \
  --save "$work/display.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; ui_fail "the support's symbols are not at the held face's corners and middle"; exit 1; }
echo "ok   the support's symbols stand at the held face's four corners and its middle"

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-display-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/display.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the reported study driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the color scales, the grid, Show Mesh and Hide Mesh on the reported study"
ui_finish "UI Simulate: how a study is shown on the reported design"
