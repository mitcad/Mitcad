#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamEdgeFill.cpp app/cam/MainWindowCam.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-cam/src/document/cam/edge_path.rs core/model-api/src/cam.rs
# check-all sources: tools/ui-scripts/cam-edge-fill.mitcad-ui tools/ui-scripts/cam-edge-fill.json
# The small edges between the ones picked round a 3D operation's Boundary:
# a click brings them and taking the edge out drops them, Select Path to
# Here and Close Boundary add the rest; and round a Pocket's area, the last
# corners too.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-edge-fill-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-edge-fill.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-edge-fill.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-edge-fill.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the block"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/plate.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM edge fill driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the small edges come with the picks and go with them; the boundary closes on demand; a pocket gets every corner"
ui_finish "UI CAM edge fill: the larger edges round a Boundary bring the small ones between them"
