#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/SweepCommands.cpp app/commands/LoftPanelExtras.cpp
# check-all sources: app/commands/LoftEdit.cpp app/framework/Selection.cpp app/MainWindowSheet.cpp
# check-all sources: geometry/src/loft.cpp geometry/src/loft_skin.cpp geometry/src/skin.cpp
# check-all sources: core/model/src/features/loft.rs core/model/src/recompute.rs tools/cli
# check-all sources: tools/ui-scripts/loft-matching.mitcad-ui tools/ui-scripts/loft-matching.json
# Loft matching points, tangent sections, connection lines, section
# sketches and Surface Loft's Guide Type (mitcad#4669): the shared input
# script tools/ui-scripts/loft-matching.mitcad-ui of
# tools/ui-loft-matching-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-loft-matching-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/loft-matching.json" --save "$MITCAD_TEST_WORK/loft-matching.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/loft-matching.mitcad-ui \
  ui_run_app loft-matching --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/loft-matching.mitcad"
ui_expect_log '^Edited F6$' 'the surface loft with a kept match and a tangent section edited'
ui_expect_log '^Surface Loft back from the sketch Sketch2$' 'a section sketch opened while a saved loft is edited, and back'
ui_expect_log '^Surface Loft back from the sketch Sketch4$' 'a section sketch opened from the panel and back'
ui_expect_log '^Added surface loft through 2 sections' 'a new surface loft along a Centerline added'
ui_expect_log '^TestDriver: done' 'matching, tangent sections, connection lines and section sketches'
ui_expect_no_log 'TestDriver: FAIL' 'no failed loft matching assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt loft matching points, tangent sections, connection lines and section sketches'
