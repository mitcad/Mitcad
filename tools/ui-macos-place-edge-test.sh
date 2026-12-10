#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/library/MountFrames.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/mounts.rs core/model-api/src/mounts.rs
# check-all sources: core/model/src/features/joint.rs core/vcs/src/library tools/cli
# Wall boards edge to edge in Place Component (mitcad#3997) on macOS,
# through the test driver (tools/ui-scripts/place-edge.mitcad-ui, the same
# script as the Linux test's), with a library of one synthetic 3 x 2 Lite
# board made here and fetched from a local git repository: in a design with
# a grounded 10 x 2 Heavy board and the origins hidden, a click on its right
# side face puts the Lite board beside it by its facing edge frame, the edge
# highlighted, and Place joins them, fronts flush.
# Usage: tools/ui-macos-place-edge-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-place-edge}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
export MITCAD_LIBRARIES_DIR=$files/cache
lib=$files/test-edge
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-edge --name "Test edge" --license MIT &&
    "$2" run "$here/ui-scripts/place-edge-board.json" --save "$files/board.mitcad" &&
    "$2" library add "$lib" "$files/board.mitcad" --id board-lite --name "Lite board" --designation "Lite board" \
      --category boards &&
    grep -q '"system": "openGrid Lite"' "$lib/mitcad-library.json" &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test board' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    "$2" run "$here/ui-scripts/place-edge.json" --save "$files/place-edge.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/place-edge.mitcad-ui \
  ui_run_app place-edge --ui=qt --no-recovery --no-mcp --open "$files/place-edge.mitcad"
ui_expect_log 'Place Component Place On: 1 face \[' "a click on the Heavy board's right side face picks it"
ui_expect_log 'Place Component pointer on edge RightEdge of [2] cells' 'the zones of the edge under the pointer'
ui_expect_log 'edge RightEdge, cell [12] of 2; target edge RightEdge highlighted, zones \([12] of 2' 'the Lite board beside it, the edge highlighted'
ui_expect_log 'by its frame LeftEdge on Target:1, edge RightEdge, cell [12] of 2: rigid joint' 'placed by its facing edge frame'
ui_expect_log 'TestDriver: done' 'the board placed edge to edge, fronts flush, the origins hidden'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
