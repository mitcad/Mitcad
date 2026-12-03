#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/MainWindow.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/document/cam/chain.rs core/model-api/src/cam.rs
# check-all sources: tools/ui-scripts/cam-select-chain.mitcad-ui tools/ui-scripts/cam-select-chain.json
# Select Chain in the milling Contour panel (mitcad#3013, GitHub
# mitcad/Mitcad#1025; app/COMMANDS.md "The CNC group"), the input script
# tools/ui-scripts/cam-select-chain.mitcad-ui on the plate of
# tools/ui-scripts/cam-select-chain.json, whose run checks the
# cam_edge_chain query on the geometry kernel first (the pocket's opening,
# the outside, the pocket's floor, each in order from the edge): a right
# click on an edge in Contour's Outlines offers Select Chain first; it adds
# the pocket's loop or the outside's, no edge twice, the other picks kept;
# a click still toggles one edge; a vertical edge is refused in words; Drill
# does not offer it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-select-chain-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-select-chain.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-select-chain.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-select-chain.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate and its chains"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/plate.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM Select Chain driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Select Chain adds the pocket's and the outside's loops, a click toggles one edge, a vertical edge is refused"
ui_finish "UI CAM Select Chain: one right click on an edge picks its whole outline in Contour's Outlines"
