#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamTabPositions.cpp app/framework/Selection.cpp
# check-all sources: core/model-cam/src/document/cam/placed_tabs.rs core/cam/src/ops/contour.rs
# check-all sources: tools/ui-scripts/cam-placed-tabs.mitcad-ui tools/cli/tests/cam_auto_bottom.json
# Holding tabs placed by clicks (mitcad#6197, GitHub mitcad/Mitcad#1870;
# app/COMMANDS.md "The CNC group"), the input script
# tools/ui-scripts/cam-placed-tabs.mitcad-ui on the plate of
# tools/cli/tests/cam_auto_bottom.json: a Contour's Tab Layout At Positions
# takes a click on two of the outline's edges as two tabs, a click on a tab
# takes it out; opened again both are there, Tab Shape Triangular is saved
# with them, and Generate and Simulate take the operation.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-placed-tabs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-placed-tabs.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-placed-tabs.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/plate.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM placed tabs driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "two clicks on the outline are two tabs, kept when opened again, triangular, generated and simulated"
ui_finish "UI CAM placed tabs: Contour's tabs where the outline is clicked, and their Triangular shape"
