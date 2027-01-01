#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/framework/Dialogs.cpp
# check-all sources: core/cam/src/post core/model-cam/src/document/cam core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-post-split.mitcad-ui tools/ui-scripts/cam-post-split.json
# Split output by tool in Post Process… (mitcad#8006), the input script
# tools/ui-scripts/cam-post-split.mitcad-ui on a setup with two tools on grbl
# (tools/ui-scripts/cam-post-split.json): a program for each tool under one
# name; files that are there are asked about once and kept; a canceled save
# writes nothing; when the second file cannot be written, the first is there
# and said to be.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-post-split-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-post-split.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-post-split.mitcad-ui
"$CLI" run "$here/ui-scripts/cam-post-split.json" --save "$WORK/cam-post-split.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
# A folder where the second program of the last step should go.
mkdir "$WORK/failed_02_T3.nc"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-post-split.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM post split driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Post Process split by tool, files kept, canceled, a failed save"

# Each program with its own tool alone, and nothing else written.
grep -qx '(Facing 1)' "$WORK/part_01_T1.nc" || ui_fail "Facing 1 is not in the first program"
grep -qx '(Facing 2)' "$WORK/part_01_T1.nc" && ui_fail "Facing 2 is in the first program"
grep -qx '(Facing 2)' "$WORK/part_02_T3.nc" || ui_fail "Facing 2 is not in the second program"
grep -q '^M0' "$WORK/part_01_T1.nc" "$WORK/part_02_T3.nc" && ui_fail "a program stops for a tool change"
cmp -s "$WORK/part_01_T1.nc" "$WORK/failed_01_T1.nc" || ui_fail "the program before the failed one is not whole"
[ "$(find "$WORK" -maxdepth 1 -type f -name '*.nc' | wc -l)" = 3 ] || ui_fail "not exactly the three programs written"
echo "ok   the programs: one per tool, none written by No, by Cancel or after the failed one"
ui_finish "UI CAM post split: a program per tool, files kept, canceled, a failed save"
