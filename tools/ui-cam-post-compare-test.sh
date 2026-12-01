#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamMachinesDialog.cpp app/cam/CamMachinesDialog.hpp
# check-all sources: core/cam/src/my_post core/model/src/document/cam core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-post-compare.mitcad-ui tools/ui-scripts/cam-post-compare.json
# Save as My Post from Edit Machine's Controller and the comparison of a
# repeat post (mitcad#2880, follow-up of mitcad#2838; app/COMMANDS.md "The
# CNC group"), the input script tools/ui-scripts/cam-post-compare.mitcad-ui
# on a router on grbl with an outside contour
# (tools/ui-scripts/cam-post-compare.json): the router's post copied from
# Edit Machine with its spindle code, dwell, tool numbers and program end
# edited and made its controller; a first post written and recorded; the
# stored program replaced by one the test controls with the computed
# fingerprints; the repeat post's dialog lists the changed lines, Cancel
# writes nothing and keeps the stored program, Write Anyway… writes the
# program and advances it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-post-compare-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-post-compare.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-post-compare.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-post-compare.json" --save "$WORK/cam-post-compare.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-post-compare.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM post compare driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Save as My Post from Edit Machine; a first post; the changed lines, Cancel and Write Anyway"

# The programs: written by the post of your own as edited, the same
# program both times; Cancel wrote no file.
FIRST=$WORK/first.nc
SECOND=$WORK/second.nc
[ -s "$FIRST" ] || ui_fail "no first program written"
[ -s "$SECOND" ] || ui_fail "no second program written"
grep -qx 'M3 S18000' "$FIRST" || ui_fail "the edited clockwise spindle code is not in the program"
grep -qx 'G4 P2 (spin-up)' "$FIRST" || ui_fail "the edited dwell is not in the program"
[ "$(tail -n 1 "$FIRST")" = M2 ] || ui_fail "the program does not end with the edited M2"
cmp -s "$FIRST" "$SECOND" || ui_fail "the program written anyway differs from the first one"
[ "$(find "$WORK" -maxdepth 1 -name '*.nc' | wc -l)" = 2 ] || ui_fail "not exactly the two programs written"
[ -s "$WORK/cam-library/posts/my-grbl.json" ] || [ -n "$(find "$WORK/cam-library" -name 'my-grbl.json' -print -quit)" ] ||
  ui_fail "the post of your own is not in the library"
echo "ok   the programs: the post's edits written; Cancel wrote nothing; Write Anyway wrote the same program"
ui_finish "UI CAM post compare: Save as My Post from Edit Machine, the changed lines, Cancel and Write Anyway"
