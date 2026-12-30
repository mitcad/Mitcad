#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildFramePlateCommand.cpp app/commands/BuildCommands.cpp app/commands/WeldCommands.cpp
# check-all sources: app/build/BuildLists.cpp app/build/CutListTables.cpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp core/model-build tools/cli
# check-all sources: tools/ui-scripts/build-frame-plate.mitcad-ui tools/ui-scripts/build-frame-plate.json
# Steel frames (mitcad#7286) on macOS, through the test driver
# (tools/ui-scripts/build-frame-plate.mitcad-ui, the same script as the
# Linux and Windows tests'), on a frame of tubes drawn in sketches made here
# by mitcad-cli: Cope in Ends and its template on a cut sheet, Frame Plate's
# four types, Weld with Whole Frame, and the lists.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-build-frame-plate-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-frame-plate}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
"$2" run "$here/ui-scripts/build-frame-plate.json" --save "$files/build-frame-plate.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/build-frame-plate.mitcad-ui \
  ui_run_app build-frame-plate --ui=qt --no-recovery --no-mcp --open "$files/build-frame-plate.mitcad"
ui_expect_log ': end a joint cope with ' 'the brace coped to the post'
ui_expect_log 'Cut sheet Add Parts dialog also lists: ' 'its template offered on the cut sheet'
for type in base end splice gusset; do
  ui_expect_log " plate\(s\) $type: " "Frame Plate, type $type"
done
ui_expect_log 'Welded the frame: ' 'every joint of the frame welded in one step'
ui_expect_log 'Cut list plates: 1 x Plate 120 x 120 x 12' 'the lists show the plates'
ui_expect_log 'TestDriver: done' 'a steel frame with its plates, its cope and its welds'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt frame plates, cope and whole frame weld'
