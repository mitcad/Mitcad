#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SweepCommands.cpp app/commands/SketchCurvePicks.cpp app/commands/CommandSupport.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/spatial-loop-profiles.mitcad-ui tools/ui-scripts/spatial-loop-profiles.json
# check-all sources: tools/cli
# The closed flat loops of a 3D sketch out of its sketch plane as profiles
# (mitcad#7383) on macOS in Qt, as tools/ui-spatial-loop-profiles-test.sh on
# Linux: the shared input script
# tools/ui-scripts/spatial-loop-profiles.mitcad-ui on the design
# tools/ui-scripts/spatial-loop-profiles.json makes, Floating and Docked.
# Usage: tools/ui-macos-spatial-loop-profiles-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-spatial-loop-profiles-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
for layout in floating docked; do
  design=$MITCAD_TEST_WORK/spatial-loop-profiles-$layout.mitcad
  "$cli" run "$here/ui-scripts/spatial-loop-profiles.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
    { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run spatial-loop-profiles.json' >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/spatial-loop-profiles.mitcad-ui \
    ui_run_app "spatial-loop-profiles-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$design"
  ui_expect_log '^Added extrude \(New Body\)' "$layout: the loop extruded"
  ui_expect_log '^Added loft \(New Body\) through 2 sections' "$layout: two loops of one sketch lofted"
  ui_expect_log '^TestDriver: done' "$layout: the hover, the picks, the solids, the edits and the cancel ran"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed step"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt closed flat loops of a 3D sketch as profiles'
