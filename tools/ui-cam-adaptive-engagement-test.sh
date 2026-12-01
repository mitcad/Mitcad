#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp core/model/src/document/cam.rs core/model/src/cam/mod.rs
# check-all sources: tools/ui-scripts/cam-adaptive-engagement.mitcad-ui tools/ui-scripts/cam-adaptive-engagement.json
# check-all sources: tools/cli/tests/cam_auto_bottom.json
# Adaptive Clearing's Maximum Engagement and no Stepover (mitcad#2824,
# GitHub mitcad/Mitcad#880; app/COMMANDS.md "The CNC group"), the input
# script tools/ui-scripts/cam-adaptive-engagement.mitcad-ui on the plate of
# tools/cli/tests/cam_auto_bottom.json with the operations of
# tools/ui-scripts/cam-adaptive-engagement.json: Adaptive Clearing shows
# Maximum Engagement, empty Auto (45°), refuses 180° and 0° at the field
# and takes 90°; neither it nor Rest Machining shows Stepover, Pocket does;
# a saved Adaptive Clearing and Rest Machining with a Stepover generate.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-adaptive-engagement-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-adaptive-engagement.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-adaptive-engagement.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-adaptive-engagement.json" --open "$WORK/plate.mitcad" \
  --save "$WORK/cam-adaptive-engagement.mitcad" > "$WORK/cli-saved.log" 2>&1 ||
  { cat "$WORK/cli-saved.log"; ui_fail "mitcad-cli: the saved operations"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-adaptive-engagement.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM adaptive engagement driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Maximum Engagement with its 45° default and its range, no Stepover on Adaptive Clearing or Rest Machining"
ui_finish "UI CAM adaptive engagement: Adaptive Clearing sets its Maximum Engagement, refuses one out of range, and neither it nor Rest Machining shows Stepover"
