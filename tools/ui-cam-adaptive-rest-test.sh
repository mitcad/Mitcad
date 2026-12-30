#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamOperationSections.cpp core/model-cam/src/document/cam.rs core/model/src/cam/mod.rs core/cam/src/ops/adaptive.rs
# check-all sources: tools/ui-scripts/cam-adaptive-rest.mitcad-ui tools/ui-scripts/cam-adaptive-ramp.json
# check-all sources: tools/cli/tests/cam_auto_bottom.json
# Adaptive Clearing's Rest Machining (app/COMMANDS.md "Adaptive Clearing's
# Rest Machining"), the input script
# tools/ui-scripts/cam-adaptive-rest.mitcad-ui on the plate of
# tools/cli/tests/cam_auto_bottom.json with the operations of
# tools/ui-scripts/cam-adaptive-ramp.json: the tick shows Rest From, is
# saved with the previous operations or a chosen one, kept when opened
# again, and taken off leaves nothing in the design; it generates.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-adaptive-rest-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-adaptive-rest.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-adaptive-rest.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-adaptive-ramp.json" --open "$WORK/plate.mitcad" \
  --save "$WORK/cam-adaptive-rest.mitcad" > "$WORK/cli-saved.log" 2>&1 ||
  { cat "$WORK/cli-saved.log"; ui_fail "mitcad-cli: the saved operations"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-adaptive-rest.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM adaptive rest driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Rest Machining ticked, kept, a chosen operation, taken off, generated"
ui_finish "UI CAM adaptive rest: Adaptive Clearing's Rest Machining"
