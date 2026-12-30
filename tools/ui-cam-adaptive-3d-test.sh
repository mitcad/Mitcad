#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamOperationSections.cpp core/model-cam/src/document/cam.rs core/model/src/cam/mod.rs core/cam/src/ops/roughing.rs
# check-all sources: tools/ui-scripts/cam-adaptive-3d.mitcad-ui tools/ui-scripts/cam-adaptive-ramp.json tools/ui-scripts/cam-adaptive-3d-large.json
# check-all sources: tools/cli/tests/cam_auto_bottom.json
# 3D Adaptive Clearing (app/COMMANDS.md "3D Adaptive Clearing"), the input
# script tools/ui-scripts/cam-adaptive-3d.mitcad-ui on the plate of
# tools/cli/tests/cam_auto_bottom.json with the operations of
# tools/ui-scripts/cam-adaptive-ramp.json: the button's ticks are saved, a
# fine step typed is kept when opened again, the tick shows and hides the
# settings on 3D Roughing, Rest Machining is saved when ticked, and it
# generates. A 3D Roughing of an area too large for its load to be measured
# (tools/ui-scripts/cam-adaptive-3d-large.json) says so (mitcad#7840).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-adaptive-3d-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-adaptive-3d.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-adaptive-3d.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-adaptive-ramp.json" --open "$WORK/plate.mitcad" \
  --save "$WORK/operations.mitcad" > "$WORK/cli-saved.log" 2>&1 ||
  { cat "$WORK/cli-saved.log"; ui_fail "mitcad-cli: the saved operations"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-adaptive-3d-large.json" --open "$WORK/operations.mitcad" \
  --save "$WORK/cam-adaptive-3d.mitcad" > "$WORK/cli-large.log" 2>&1 ||
  { cat "$WORK/cli-large.log"; ui_fail "mitcad-cli: the large area"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-adaptive-3d.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM adaptive 3D driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "3D Adaptive Clearing made, kept, a fine step typed, unticked, generated"
ui_finish "UI CAM adaptive 3D: 3D Adaptive Clearing"
