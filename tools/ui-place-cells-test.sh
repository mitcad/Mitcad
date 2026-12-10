#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/commands/GridCells.hpp app/library/MountFrames.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionHover.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/OcctViewer.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/document/mounts.rs core/model-api/src/mounts.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/place-cells.mitcad-ui tools/ui-scripts/place-cells.json
# check-all sources: tools/ui-scripts/place-cells-bin.json
# Several cells at once in Place Component (mitcad#3997) through the real
# UI, the shared input script tools/ui-scripts/place-cells.mitcad-ui (also
# run by tools/ui-macos-place-cells-test.sh), with a library of one
# synthetic 1 x 1 bin made here (mitcad-cli) and fetched from a local git
# repository: on a grounded baseplate of 4 x 3 cells, the preview follows
# the pointer over the grid, also over a hole, clicks toggle cells, the
# pointer's cell shows where the next one goes, a drag over the grid holds
# the block of cells along it and chooses its free cells, Place places them
# all in one undo step, and Fill Free Cells chooses the other free cells,
# the taken ones skipped.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-place-cells-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-place-cells.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-cells
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the bin with its foot frame, tagged and fetched.
"$cli" library init "$lib" --id test-cells --name "Test cells" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/place-cells-bin.json" --save "$work/bin.mitcad" \
  > "$work/bin.log" 2>&1 || { cat "$work/bin.log"; ui_fail 'mitcad-cli: the bin'; }
"$cli" library add "$lib" "$work/bin.mitcad" --id bin --name "Cell bin" --designation "Cell bin" \
  --category bins > /dev/null || ui_fail 'library add bin'
grep -q '"kind": "foot"' "$lib/mitcad-library.json" || ui_fail "library add wrote no foot frame"
"$cli" library check "$lib" > /dev/null || ui_fail 'the library has errors'
g "$lib" add -A
g "$lib" commit -q -m 'Test bin'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
"$cli" run "$here/ui-scripts/place-cells.json" --save "$work/place-cells.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
echo "ok   the library's bin lists its foot frame; the design with the baseplate"

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/place-cells.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/place-cells.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the several-cells driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the several-cells driver failed'; exit 1; }
ui_expect_log 'Place Component cells: took out the cells over (1, 1); 1 chosen: (2, 1)' 'a chosen cell clicked again is taken out'
ui_expect_log 'Inspect Place Component: place part Cell bin (pointer): frame foot (foot), rigid joint, on Baseplate:1, cell (2, 2)' 'the preview follows the pointer over a hole on the grid'
ui_expect_log 'Place Component pointer over cell (3, 2): it fits' 'with cells chosen the pointer shows where the next one goes'
ui_expect_log 'Place Component drag: cells (1, 2) to (2, 3), a block of 2 x 2 cells' 'a drag holds the block of cells along the grid'
ui_expect_log 'a rectangle chose 4 more; 5 chosen: (2, 1), (1, 2), (2, 2), (1, 3), (2, 3)' 'a drag chooses the free cells of its block'
ui_expect_log 'on 5 cells of Baseplate:1 in one step: (2, 1), (1, 2)' 'Place places the chosen cells in one step'
ui_expect_log 'Fill Free Cells chose 6 more; 7 chosen: (3, 1), (1, 1), (4, 1)' 'Fill Free Cells skips the taken cells'
ui_expect_log 'TestDriver: done' 'several cells placed at once, one undo step each Place'
ui_finish 'UI place several cells at once'
