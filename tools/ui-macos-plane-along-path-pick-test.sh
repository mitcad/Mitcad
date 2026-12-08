#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/commands/CommandSupport.cpp app/commands/SpatialPaths.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp tools/cli
# check-all sources: tools/ui-scripts/plane-along-path-pick.mitcad-ui tools/ui-scripts/plane-along-path-pick.json
# Plane Along Path with its Path picked in the view (mitcad#3700) on macOS,
# through the test driver (tools/ui-scripts/plane-along-path-pick.mitcad-ui,
# the same script as the Linux and Windows tests'): two top edges of a
# block and then two lines of a 2D sketch clicked in the view make one path
# each, its ends marked Distance 0 and Distance 1; the plane saved on the
# two sketch curves opens for edit with them.
# Usage: tools/ui-macos-plane-along-path-pick-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-plane-along-path-pick}"
UI_TIMEOUT=360
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/plane-along-path-pick.json" --save "$UI_OUT/files/plane-along-path-pick.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/plane-along-path-pick.mitcad-ui \
  ui_run_app plane-along-path-pick --ui=qt --no-recovery --no-mcp --open "$UI_OUT/files/plane-along-path-pick.mitcad"
ui_expect_log 'Plane Along Path Path: 2 edges' 'two edges clicked in the view make the path'
ui_expect_log 'Plane Along Path Path: 2 sketch curves' 'two sketch curves clicked in the view make the path'
ui_expect_log 'Added Plane Along Path as F4' 'OK saved the plane on the two sketch curves'
ui_expect_log 'Edited F4' 'the saved path of two sketch curves opened for edit and kept'
ui_expect_log 'TestDriver: done' 'Plane Along Path picked in the view'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
