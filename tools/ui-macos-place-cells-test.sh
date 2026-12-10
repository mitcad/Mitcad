#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/commands/GridCells.hpp app/library/MountFrames.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionHover.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/OcctViewer.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/document/mounts.rs core/model-api/src/mounts.rs core/vcs/src/library tools/cli
# Several cells at once in Place Component (mitcad#3997) on macOS, through
# the test driver (tools/ui-scripts/place-cells.mitcad-ui, the same script
# as the Linux test's), with a library of one synthetic 1 x 1 bin made here
# and fetched from a local git repository: on a grounded baseplate of 4 x 3
# cells, the preview follows the pointer over the grid, also over a hole,
# clicks toggle cells, the pointer's cell shows where the next one goes, a
# drag over the grid holds the block of cells along it and chooses its free
# cells, Place places them all in one undo step, and Fill Free Cells
# chooses the other free cells, the taken ones skipped.
# Usage: tools/ui-macos-place-cells-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-place-cells}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
export MITCAD_LIBRARIES_DIR=$files/cache
lib=$files/test-cells
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-cells --name "Test cells" --license MIT &&
    "$2" run "$here/ui-scripts/place-cells-bin.json" --save "$files/bin.mitcad" &&
    "$2" library add "$lib" "$files/bin.mitcad" --id bin --name "Cell bin" --designation "Cell bin" \
      --category bins &&
    grep -q '"kind": "foot"' "$lib/mitcad-library.json" &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test bin' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    "$2" run "$here/ui-scripts/place-cells.json" --save "$files/place-cells.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/place-cells.mitcad-ui \
  ui_run_app place-cells --ui=qt --no-recovery --no-mcp --open "$files/place-cells.mitcad"
ui_expect_log 'Place Component cells: took out the cells over \(1, 1\); 1 chosen: \(2, 1\)' 'a chosen cell clicked again is taken out'
ui_expect_log 'Inspect Place Component: place part Cell bin \(pointer\): frame foot \(foot\), rigid joint, on Baseplate:1, cell \(2, 2\)' 'the preview follows the pointer over a hole on the grid'
ui_expect_log 'Place Component pointer over cell \(3, 2\): it fits' 'with cells chosen the pointer shows where the next one goes'
ui_expect_log 'Place Component drag: cells \(1, 2\) to \(2, 3\), a block of 2 x 2 cells' 'a drag holds the block of cells along the grid'
ui_expect_log 'a rectangle chose 4 more; 5 chosen: \(2, 1\), \(1, 2\), \(2, 2\), \(1, 3\), \(2, 3\)' 'a drag chooses the free cells of its block'
ui_expect_log 'on 5 cells of Baseplate:1 in one step: \(2, 1\), \(1, 2\)' 'Place places the chosen cells in one step'
ui_expect_log 'Fill Free Cells chose 6 more; 7 chosen: \(3, 1\), \(1, 1\), \(4, 1\)' 'Fill Free Cells skips the taken cells'
ui_expect_log 'TestDriver: done' 'several cells placed at once, one undo step each Place'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
