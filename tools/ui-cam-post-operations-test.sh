#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentHost.hpp app/cam/MainWindowCam.cpp
# check-all sources: core/cam/src/turning core/model/src/document/cam.rs core/model/src/document/cam tools/cli
# check-all sources: tools/ui-scripts/cam-post-operations.mitcad-ui tools/ui-scripts/cam-post-operations.json
# Post Process… on an operation's Browser row (mitcad#2806, GitHub
# mitcad/Mitcad#875; app/COMMANDS.md "The CNC group"), the input script
# tools/ui-scripts/cam-post-operations.mitcad-ui on a block turned on a
# lathe (tools/ui-scripts/cam-post-operations.json: facing, roughing and
# finishing with canned cycles on the Fanuc turning dialect): Turn
# Finishing 1's row posts the finish alone, the dialog naming it and
# warning that the two earlier operations are left out; the program is
# named for it, writes the finish as moves (no G70 pointing at a G71 that
# is not there) and has no other operation.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-post-operations-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-post-operations.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-post-operations.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-post-operations.json" --save "$WORK/cam-post-operations.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-post-operations.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM post operations driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Post Process… on Turn Finishing 1's row: the dialog and the program"

# The program: the finish alone, named for it, as moves.
FILE=$WORK/finish.nc
[ -s "$FILE" ] || ui_fail "no program written"
grep -qxF 'O2001 (SETUP 1: TURN FINISHING 1 ONLY [AFTER 2 EARLIER OPERATIONS])' "$FILE" ||
  ui_fail "the program is not named for the finish after two earlier operations"
grep -qxF '(TURN FINISHING 1)' "$FILE" || ui_fail "the finish is not in the program"
for absent in '(TURN FACING 1)' '(TURN ROUGHING 1)' 'G70' 'G71'; do
  grep -qF -- "$absent" "$FILE" && ui_fail "$absent is in the program of the finish alone"
done
grep -qx 'T0101' "$FILE" || ui_fail "the finish's tool change is not in the program"
grep -q '^G1 ' "$FILE" || ui_fail "the finish's moves are not in the program"
echo "ok   the program: the finish alone, named for it, written as moves"
ui_finish "UI CAM post operations: Post Process… on an operation's Browser row"
