#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/CommandSession.cpp app/framework/NoteRow.cpp
# check-all sources: app/cam/MainWindowCam.cpp tools/ui-scripts/cam-heights.mitcad-ui
# check-all sources: tools/ui-scripts/cam-adaptive-ramp.json tools/cli/tests/cam_auto_bottom.json
# The heights of a milling operation in the view (docs/cam.md "The heights
# in the view"), the input script tools/ui-scripts/cam-heights.mitcad-ui on
# the plate of tools/cli/tests/cam_auto_bottom.json with the operations of
# tools/ui-scripts/cam-adaptive-ramp.json: a drag of a height's name moves
# it and stops at the heights beside it, a click types over it, a Clearance
# that is not above the stock is not finished, and its button puts it right.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-heights-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-heights.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-heights.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-adaptive-ramp.json" --open "$WORK/plate.mitcad" \
  --save "$WORK/cam-heights.mitcad" > "$WORK/cli-saved.log" 2>&1 ||
  { cat "$WORK/cli-saved.log"; ui_fail "mitcad-cli: the saved operations"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-heights.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM heights driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the heights' names drag, stop at their neighbours, are typed over, and a wrong one is put right"
ui_finish "UI CAM heights"
