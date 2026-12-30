#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamRouter.cpp app/cam/MainWindowCam.cpp
# check-all sources: core/cam/src/ops/router.rs core/cam/src/router.rs core/model-cam/src/document/cam/router.rs
# check-all sources: core/model/src/features/router_edge.rs core/model/src/cam core/model-cam/src/cam tools/cli
# check-all sources: tools/ui-scripts/cam-router-edge.mitcad-ui tools/ui-scripts/cam-router-edge.json
# Router Edge Milling (mitcad#2604, step 7; app/COMMANDS.md "Router Edge
# Milling"), the input script tools/ui-scripts/cam-router-edge.mitcad-ui on
# a board with a roundover along its front edge and a stopped dovetail
# groove, and a router with those bits (tools/ui-scripts/cam-router-edge.json):
# both Router Edges milled with the bits the model takes from the library,
# generated up to date, one edited from its Browser row.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-router-edge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-router-edge.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-router-edge.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-router-edge.json" --save "$WORK/cam-router-edge.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-router-edge.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM router edge driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "two Router Edges milled with their own bits, generated, one edited"
ui_finish "UI CAM router edge: Router Edge Milling runs a Router Edge's cut with its own router bit"
