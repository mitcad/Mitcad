#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildFramePlateCommand.cpp app/commands/BuildCommands.cpp app/commands/WeldCommands.cpp
# check-all sources: app/build/BuildModel.cpp app/build/BuildParts.cpp app/build/BuildLists.cpp app/build/CutListTables.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/framework/CommandSession.cpp app/framework/Selection.cpp
# check-all sources: app/framework/TestDriver.cpp app/MainWindow.cpp
# check-all sources: core/model/src/features/frame_plate.rs core/model/src/features/frame_plate/shape.rs
# check-all sources: core/model/src/features/plate_cut.rs core/model/src/features/cope.rs
# check-all sources: core/model/src/features/weld core/model/src/build core/model-build
# check-all sources: core/model-api/src/build.rs core/model-api/src/frame_plates.rs core/model-api/src/cut_sheets.rs
# check-all sources: tools/cli tools/ui-scripts/build-frame-plate.mitcad-ui tools/ui-scripts/build-frame-plate.json
# Steel frames (mitcad#7286) through the real UI, the shared input script
# tools/ui-scripts/build-frame-plate.mitcad-ui (also run by
# tools/ui-windows-build-frame-plate-test.ps1 and
# tools/ui-macos-build-frame-plate-test.sh), on a frame of tubes drawn in
# sketches (mitcad-cli; no library): Cope in Ends and its template on a cut
# sheet, Frame Plate's four types, Weld with Whole Frame, and the lists.
# One app start.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-frame-plate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-frame-plate.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/build-frame-plate.json" --save "$work/build-frame-plate.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; ui_fail 'mitcad-cli: the design'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-frame-plate.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-frame-plate.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the frame plate driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log ': end a joint cope with ' 'the brace coped to the post'
ui_expect_log 'Cut sheet Add Parts dialog also lists: ' 'its template offered on the cut sheet'
for type in base end splice gusset; do
  ui_expect_log " plate(s) $type: " "Frame Plate, type $type"
done
ui_expect_log 'Welded the frame: ' 'every joint of the frame welded in one step'
ui_expect_log 'Cut list plates: 1 x Plate 120 x 120 x 12' 'the lists show the plates'
ui_expect_log 'TestDriver: done' 'a steel frame with its plates, its cope and its welds'
ui_finish 'UI frame plates, cope and whole frame weld'
