#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamDeburrPanel.cpp app/cam/CamOperationSections.cpp
# check-all sources: core/model-cam/src/document/cam/deburr.rs core/cam/src/ops/deburr.rs
# check-all sources: tools/ui-scripts/cam-deburr.mitcad-ui tools/cli/tests/cam_deburr.json
# Deburr's panel (app/COMMANDS.md "Deburr's panel"), the input script
# tools/ui-scripts/cam-deburr.mitcad-ui on the design of
# tools/cli/tests/cam_deburr.json with its saved operations: the panel opens
# with the saved values and keeps them; a new one takes the chamfer mill and
# needs no picks; one of all but a picked edge; all generate.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-deburr-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-deburr.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-deburr.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_deburr.json" --save "$WORK/cam-deburr.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the block and its operations"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-deburr.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM deburr driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Deburr's values kept, one without picks, one of all but a picked edge"
ui_finish "UI CAM deburr: the panel's edges, Break Width and holes"
