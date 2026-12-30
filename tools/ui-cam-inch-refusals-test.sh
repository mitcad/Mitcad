#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamMessages.cpp app/cam/CamHoles.cpp app/cam/CamUnitTexts.cpp
# check-all sources: app/framework/LengthUnits.cpp core/model-cam/src/document/cam/holes.rs core/model-cam/src/document/cam/turning.rs
# check-all sources: core/cam/src/ops/pocket.rs core/cam/src/ops/vcarve.rs core/model-cam/src/document/cam.rs
# check-all sources: app/MainWindow.cpp tools/cli
# check-all sources: tools/ui-scripts/cam-inch-refusals.mitcad-ui tools/ui-scripts/cam-inch-refusals.json
# Refusals with a length in them and Edit Setup's machine position in an inch
# design (mitcad#6495, GitHub mitcad/Mitcad#1889;
# app/command-notes/cnc-refusals-design-unit.md), the input script
# tools/ui-scripts/cam-inch-refusals.mitcad-ui on
# tools/ui-scripts/cam-inch-refusals.json: Generate's and the Drill panel's
# refusals, a lathe's bar and Adaptive Clearing's note on its Predrill
# Position (mitcad#6644) and its Clearance Height below the Clamp Height
# (mitcad#6648) in inches, in mm in the log; Machine X, Y and Z
# in inches, a field left as shown kept to the last digit; then the same
# texts in millimeters; V-Carve's Tolerance refused at Finish in both units
# (mitcad#6503).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-inch-refusals-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-inch-refusals.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-inch-refusals.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-inch-refusals.json" --save "$WORK/cam-inch-refusals.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-inch-refusals.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM inch refusals driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the refusals and the machine position in inches, then in millimeters"
ui_finish "UI CAM inch refusals: Generate, the Drill panel and Edit Setup show the design's unit"
