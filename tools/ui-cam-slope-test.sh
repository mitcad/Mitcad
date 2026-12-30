#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamOperationSections.cpp
# check-all sources: core/model-cam/src/document/cam/slope.rs core/cam/src/ops/slope.rs core/cam/src/ops/slope/been.rs
# check-all sources: tools/ui-scripts/cam-slope.mitcad-ui tools/ui-scripts/cam-slope.json
# Slope Finishing's panel (app/command-notes/slope-finishing.md), the input
# script tools/ui-scripts/cam-slope.mitcad-ui on the design of
# tools/ui-scripts/cam-slope.json: a pocket's rim that is not level picked
# as the Boundary by one edge and Select Chain, a face to avoid with its
# clearance, both kept and generated behind a roughing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-slope-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-slope.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-slope.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-slope.json" --save "$WORK/cam-slope.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the block and its operations"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-slope.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM slope driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the rim by one edge, a face to avoid, both kept"
ui_finish "UI CAM slope: the Boundary's edges, the faces to avoid and the empty fields"
