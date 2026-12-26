#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp core/model-api/src/simulation.rs
# check-all sources: core/model-api/src/simulation_report.rs core/fea/src/quality.rs
# check-all sources: tools/ui-scripts/simulate-owner-design.mitcad-ui tools/ui-scripts/simulate-owner-design.json
# An owner's design end to end in the Simulate workspace (mitcad#3352,
# mitcad#3881) in the Qt frontend on macOS: the shared steps
# tools/ui-scripts/simulate-owner-design.mitcad-ui (also run by
# tools/ui-simulate-owner-design-test.sh on Linux and
# tools/ui-windows-simulate-owner-design-test.ps1) on one of the owner's own
# designs of the private test files (MITCAD_DESIGN_CORPUS, a path list;
# never committed), found by its content id (the first 8 hex digits of its
# SHA-256) and copied with its project's store (.mitcad/) into the test's
# own folder; mitcad-cli sets a static study of one of its bodies up
# (tools/ui-scripts/simulate-owner-design.json), and the app checks it,
# solves it, shows its results with the lowest and highest values marked,
# shows the mesh with its worst elements and saves the report. Skipped (77)
# without the design.
# Usage: bash tools/ui-macos-simulate-owner-design-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
design_id=025aacdc
design=""
IFS=: read -r -a folders <<< "${MITCAD_DESIGN_CORPUS:-}"
for folder in ${folders[@]+"${folders[@]}"}; do
  [ -d "$folder" ] || continue
  while IFS= read -r -d '' candidate; do
    if [ "$(shasum -a 256 "$candidate" | cut -c1-8)" = "$design_id" ]; then
      design=$candidate
      break 2
    fi
  done < <(find "$folder" -name '*.mitcad' -type f -not -path '*/.mitcad/*' -print0 2> /dev/null)
done
if [ -z "$design" ]; then
  echo "SKIP: the owner's design $design_id of the private test files (MITCAD_DESIGN_CORPUS) is not here"
  exit 77
fi
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
ui_init "$1" "${3:-ui-macos-simulate-owner-design}"
# A warm build may retain prior solver results. Start this test with a
# fresh project so it exercises meshing and solving every time.
MITCAD_TEST_WORK=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 2
export MITCAD_TEST_WORK
export MITCAD_NO_UPDATE_CHECK=1
project=$MITCAD_TEST_WORK/project
mkdir -p "$project"
# The design and its project's store in the test's folder: the run writes
# nothing next to the private test files.
store=$(dirname "$design")/.mitcad
[ -d "$store" ] && cp -R "$store" "$project/.mitcad"
cp "$design" "$project/design.mitcad"
"$cli" run "$here/ui-scripts/simulate-owner-design.json" --open "$project/design.mitcad" \
  --save "$project/study.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  echo "FAIL: mitcad-cli did not set the study up"
  exit 1
}
UI_TIMEOUT=900
MITCAD_TEST_INPUT=$here/ui-scripts/simulate-owner-design.mitcad-ui \
  ui_run_app simulate-owner-design --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$project/study.mitcad"
ui_expect_log 'TestDriver: done' "the owner's design checked, solved, its results, mesh and report shown"
ui_expect_log '^Simulation solved Lid: 1 load case[(]s[)], solved$' "the owner's design meshed and solved"
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed'
if grep -q '<h1>Lid: simulation report</h1>' "$MITCAD_TEST_WORK/lid-report.html" 2> /dev/null &&
  grep -q 'data:image/png;base64,' "$MITCAD_TEST_WORK/lid-report.html"; then
  ui_pass 'the report written with its picture'
else
  ui_fail 'the report has no title or no picture of the view'
fi
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: the Simulate workspace on an owner's design; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: the Simulate workspace on an owner's design; evidence in $UI_OUT"
