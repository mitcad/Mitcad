#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/MainWindow.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-cam/src/document/cam/chain.rs core/model-api/src/cam.rs
# check-all sources: tools/ui-scripts/cam-select-chain-pocket.mitcad-ui tools/ui-scripts/cam-select-chain.json
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp
# Select Chain in the Pocket and Adaptive Clearing panels (AF3b P1), the
# input script tools/ui-scripts/cam-select-chain-pocket.mitcad-ui on the
# plate of tools/ui-scripts/cam-select-chain.json: a right click on a floor
# edge of the pocket in Adaptive Clearing's Areas offers Select Chain and
# picks the floor's four edges; Pocket offers it too; Rest Machining does
# not. The picked outline is drawn bolder there than Fillet draws the same
# edge (AF3b P4: wider, over a rim, lifted over its faces; measured in the
# view's frame).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-select-chain-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-select-chain-pocket.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-select-chain-pocket.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-select-chain.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate and its chains"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/plate.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM Select Chain (Pocket, Adaptive) driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Select Chain on a floor edge picks the floor's outline in Adaptive Clearing and Pocket, not in Rest Machining"
ui_finish "UI CAM Select Chain (Pocket, Adaptive): one right click on a floor edge picks the floor's outline"
