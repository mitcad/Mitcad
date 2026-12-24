#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceTypeAnalysis.cpp app/commands/SurfaceTypeAnalysis.hpp app/commands/InspectCommands.cpp
# check-all sources: app/commands/PrintAnalysis.cpp app/commands/PrintAnalysis.hpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp app/view/PrintOverlay.hpp app/browser app/framework/Theme.cpp
# check-all sources: core/model/src/document/surface_type_analysis.rs core/model/src/document/analyses.rs core/model-api/src/surface_types.rs
# check-all sources: geometry/src/surface_type.cpp core/cpp/bridge/surface_types.cpp
# check-all sources: tools/ui-scripts/surface-type-analysis.mitcad-ui tools/ui-scripts/surface-type-analysis.json tools/cli
# Surface Type Analysis (mitcad#5960) through the real UI, the shared input
# script tools/ui-scripts/surface-type-analysis.mitcad-ui (also run by
# tools/ui-windows-surface-type-analysis-test.ps1 and
# tools/ui-macos-surface-type-analysis-test.sh) on the five primitives
# mitcad-cli makes of tools/ui-scripts/surface-type-analysis.json. Inspect >
# Surface Type Analysis gives each body's classes and the total (10 planar
# faces, one each cylindrical, conical, spherical and toroidal); OK keeps it
# as SurfaceType1, which is hidden, shown, edited, saved (checked in the
# file here), deleted and undone. The view's picture stays in the work
# folder (build/ui-surface-type-analysis, overwritten by the next run; it
# is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-type-analysis-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-surface-type-analysis
mkdir -p "$work"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/surface-types.mitcad
"$cli" run "$here/ui-scripts/surface-type-analysis.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the five primitives"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/surface-type-analysis.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "surface type analysis driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Inspect Surface Type Analysis: Body1 planar 6 face(s) 2200.0 mm^2' 'the box: six planar faces'
ui_expect_log 'total planar 10 face(s) 3192.7 mm^2' 'the total of the five bodies'
ui_expect_log 'Kept Surface Type Analysis as SurfaceType1' 'kept in the document'
ui_expect_log 'Deleted analysis SurfaceType1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Surface Type Analysis through the UI'
grep -q '"type": "surface_type"' "$file" || ui_fail "no surface type analysis in the saved file"
grep -q '"name": "SurfaceType1"' "$file" || ui_fail "no SurfaceType1 in the saved file"
echo "ok   the analysis is in the saved file"
[ -s "$work/surface-type-analysis.png" ] || ui_fail "no picture surface-type-analysis.png"
echo "ok   a picture of the classes' colors: $work/surface-type-analysis.png"
[ -n "$shot" ] && cp "$work/surface-type-analysis.png" "$shot"
ui_finish 'UI surface type analysis test'
