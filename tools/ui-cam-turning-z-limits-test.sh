#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp app/framework/CommandPanel.cpp
# check-all sources: tools/ui-scripts/cam-turning-z-limits.mitcad-ui tools/ui-scripts/cam-turning-z-limits.json
# The lathe's Z limits named Limit Z+ and Limit Z- (mitcad#2945, GitHub
# mitcad/Mitcad#948, app/COMMANDS.md "The lathe's Z limits named Limit Z+
# and Limit Z-"), the input script
# tools/ui-scripts/cam-turning-z-limits.mitcad-ui on a design saved by the
# command line (tools/ui-scripts/cam-turning-z-limits.json) with a Turn
# Roughing and, on a Reverse Z setup, a Turn Finishing with limits: each
# reopened with its values in the same fields, Limit Z+ and Limit Z- with
# their tooltips, values typed stored as limit_from and limit_to; new
# operations with empty limits and the same names and tooltips.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-turning-z-limits-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-turning-z-limits.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-turning-z-limits.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turning-z-limits.json" --save "$WORK/cam-turning-z-limits.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-turning-z-limits.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM turning Z limits driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the saved limits reopened in Limit Z+ and Limit Z-, typed values stored, new panels"
ui_finish "UI CAM turning: the Z limits named Limit Z+ and Limit Z-"
