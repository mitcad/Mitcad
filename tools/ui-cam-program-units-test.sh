#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamProgramUnits.hpp app/cam/MainWindowCam.cpp tools/cli core/model/src/cam/setup_post.rs
# check-all sources: tools/ui-scripts/cam-program-units.mitcad-ui tools/ui-scripts/cam-default-machine.json
# New Setup's Program Units from the design's length unit (mitcad#3314,
# GitHub mitcad/Mitcad#894; app/COMMANDS.md "The CNC group"), the input
# script tools/ui-scripts/cam-program-units.mitcad-ui on
# tools/ui-scripts/cam-default-machine.json: Inches in an inch or foot
# design, Millimeters in a millimetre or centimetre one; an edit loads the
# setup's own units, also when they differ from the design's; New Setup
# takes the last setup's units when it chose them (mitcad#5152).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-program-units-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-program-units.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-program-units.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-default-machine.json" --save "$WORK/cam-program-units.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-program-units.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM program units driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Program Units from the design's unit, an edit's from the setup"
ui_finish "UI CAM program units: New Setup starts with the design's length unit"
