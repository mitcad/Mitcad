#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/library/MountFrames.cpp app/library/PartPicker.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/mounts.rs core/model-api/src/mounts.rs
# check-all sources: core/model/src/features/joint.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/place-edge.mitcad-ui tools/ui-scripts/place-edge.json
# check-all sources: tools/ui-scripts/place-edge-board.json
# Wall boards edge to edge in Place Component (mitcad#3997) through the real
# UI, the shared input script tools/ui-scripts/place-edge.mitcad-ui (also
# run by tools/ui-macos-place-edge-test.sh), with a library of one
# synthetic 3 x 2 Lite board made here (mitcad-cli) and fetched from a local
# git repository: its manifest lists its grid's system and the systems its
# choice System offers; in a design with a grounded 10 x 2 Heavy board and
# View > Show > Origins off, a click on the Heavy board's right side face
# puts the Lite board beside it by its facing edge frame, the edge
# highlighted, and Place joins them rigidly, fronts flush.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-place-edge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-place-edge.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-edge
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the Lite board with its frames, tagged and fetched.
"$cli" library init "$lib" --id test-edge --name "Test edge" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/place-edge-board.json" --save "$work/board.mitcad" \
  > "$work/board.log" 2>&1 || { cat "$work/board.log"; ui_fail 'mitcad-cli: the board'; }
"$cli" library add "$lib" "$work/board.mitcad" --id board-lite --name "Lite board" --designation "Lite board" \
  --category boards > /dev/null || ui_fail 'library add board-lite'
grep -q '"system": "openGrid Lite"' "$lib/mitcad-library.json" || ui_fail "library add wrote no grid system"
grep -q '"system_options"' "$lib/mitcad-library.json" || ui_fail "library add wrote no system options"
"$cli" library check "$lib" > /dev/null || ui_fail 'the library has errors'
g "$lib" add -A
g "$lib" commit -q -m 'Test board'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
"$cli" run "$here/ui-scripts/place-edge.json" --save "$work/place-edge.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
echo "ok   the library's board lists its systems; the design with the Heavy board"

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/place-edge.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/place-edge.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the edge placement driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the edge placement driver failed'; exit 1; }
ui_expect_log 'Place Component Place On: 1 face' "a click on the Heavy board's right side face picks it"
ui_expect_log 'Place Component pointer on edge RightEdge of 2 cells' 'the zones of the edge under the pointer'
ui_expect_log '; target edge RightEdge highlighted, zones (' 'the Lite board beside it, the edge highlighted'
ui_expect_log 'by its frame LeftEdge on Target:1, edge RightEdge' 'placed by its facing edge frame'
ui_expect_log 'TestDriver: done' 'the board placed edge to edge, fronts flush, the origins hidden'
ui_finish 'UI place a board edge to edge'
