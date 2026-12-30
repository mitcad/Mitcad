#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam app/view/CamToolpathOverlay.cpp app/resources/layout/default.json
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-cam/src/document/cam/ core/model-api/src/cam.rs core/cam tools/cli
# check-all sources: tools/ui-scripts/cam-turning.mitcad-ui tools/ui-scripts/cam-turning.json
# CAM turning in the CNC group (mitcad#1869, app/COMMANDS.md "Turning in
# the CNC group"), the shared input script
# tools/ui-scripts/cam-turning.mitcad-ui (also run by
# tools/ui-windows-cam-turning-test.ps1 and tools/ui-macos-cam-turning-test.sh)
# on a block turned on a lathe (tools/ui-scripts/cam-turning.json): a lathe
# setup; Turn Facing, Turn Roughing, Turn Finishing, Threading and Parting
# Off from their panels; Generate (every operation up to date and drawn);
# Simulate in the player (the turned stock drawn as its section revolved,
# its summary, nothing cut into the part, the operation jumps and the
# end); Post
# Process… to the Fanuc turning dialect: the file written with New
# Setup's program number, the five operations, M30 and the tape mark at its
# end. The program's codes are the model's, tested in
# core/model-tests/cam/src/turning_tests.rs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-turning-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-turning.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-turning.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turning.json" --save "$WORK/cam-turning.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-turning.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM turning driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a lathe setup, five turning operations, generate, simulate and post"

# The program of the setup made in the panel, written whole.
FILE=$WORK/setup1.nc
[ -s "$FILE" ] || ui_fail "no program written"
[ "$(sed -n 1p "$FILE")" = "%" ] || ui_fail "the program does not start with the tape mark: $(head -2 "$FILE")"
[ "$(sed -n 2p "$FILE")" = "O1000 (SETUP 1)" ] || ui_fail "the program's number is not first: $(sed -n 2p "$FILE")"
for name in "TURN FACING 1" "TURN ROUGHING 1" "TURN FINISHING 1" "THREADING 1" "PARTING OFF 1"; do
  grep -qxF "($name)" "$FILE" || ui_fail "no $name in the program"
done
[ "$(tail -n 2 "$FILE" | tr '\n' '|')" = "M30|%|" ] || ui_fail "the program does not end with M30 and the tape mark"
echo "ok   the program: its number, the five operations, M30 and the tape mark at the end"
ui_finish "UI CAM turning: the lathe operations in the CNC group"
