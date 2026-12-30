#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamPlayer.cpp app/cam/CamPlayback.cpp app/cam/CamPlayerDock.cpp
# check-all sources: app/cam/CamMessages.cpp core/cam/src/stock/loose.rs core/model-cam/src/document/cam/playback.rs
# check-all sources: tools/ui-scripts/cam-loose-piece.mitcad-ui tools/ui-scripts/cam-loose-piece.json
# A piece cut free with nothing holding it (mitcad#7308; docs/cam.md "Stock
# simulation"), the input script tools/ui-scripts/cam-loose-piece.mitcad-ui
# on tools/ui-scripts/cam-loose-piece.json: Simulate warns of a part cut out
# of its sheet without holding tabs, with its size, its place and the
# operation, and lists it under Problems; Post Process writes the program
# all the same; with tabs nothing is said.
#
# Runs headless on Xvfb (see ui-test-lib.sh). UI_SHOTS=dir keeps the
# picture of the player at the piece.
# Usage: tools/ui-cam-loose-piece-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-loose-piece.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-loose-piece.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-loose-piece.json" --save "$WORK/cam-loose-piece.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-loose-piece.mitcad"
for _ in $(seq 1 500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
[ -z "${UI_SHOTS:-}" ] || cp "$WORK"/*.png "$UI_SHOTS"/
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM loose piece driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a part cut free is warned of, its program written, and with tabs nothing is said"
ui_finish "UI CAM loose piece: Simulate warns of a part cut free with nothing holding it"
