#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: core/model/src/document/cam.rs core/model/src/document/cam core/model-api/src/cam.rs
# check-all sources: tools/ui-scripts/cam-auto-bottom.mitcad-ui tools/ui-scripts/cam-auto-bottom.json
# check-all sources: tools/cli/tests/cam_auto_bottom.json
# Auto Bottom in the milling Contour panel (mitcad#2792, follow-up of
# mitcad#2702; app/COMMANDS.md "The CNC group"), the input script
# tools/ui-scripts/cam-auto-bottom.mitcad-ui on the plate of
# tools/cli/tests/cam_auto_bottom.json with a saved Contour of before
# mitcad#2702 (tools/ui-scripts/cam-auto-bottom.json): a Contour on the
# pocket's floor shows Bottom Auto (-4 mm), an Outside Contour of the top
# Auto (-10 mm); Generate's message names each depth (the cut-out's -10 mm);
# the saved Contour shows its stock bottom with the opt-in, keeps -10 mm
# through an edit without it and cuts to the floor after it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-auto-bottom-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-auto-bottom.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-auto-bottom.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-auto-bottom.json" --open "$WORK/plate.mitcad" --save "$WORK/cam-auto-bottom.mitcad" \
  > "$WORK/cli-saved.log" 2>&1 ||
  { cat "$WORK/cli-saved.log"; ui_fail "mitcad-cli: the saved contour"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-auto-bottom.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM Auto Bottom driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Bottom Auto (-4 mm) on the floor, (-10 mm) for the cut-out, Generate's depths, a saved Contour's opt-in"
ui_finish "UI CAM Auto Bottom: the Contour panel shows the resolved Bottom, Generate names the depths, a saved Contour changes depth only after its opt-in"
