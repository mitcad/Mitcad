#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Point Cloud Display (mitcad#3533) on macOS, through the test driver: the
# shared steps tools/ui-scripts/point-cloud-display.mitcad-ui (also run by
# tools/ui-point-cloud-display-test.sh and
# tools/ui-windows-point-cloud-display-test.ps1) on the design mitcad-cli
# makes of tools/ui-scripts/point-cloud-display.json: a block, a placed
# component with a sketch, an inclined construction plane and a cloud of
# 26 points. The panel sets point size, opacity and colors; its clip keeps
# the points in a box, about a face, an origin plane, the inclined plane
# and the placed sketch's plane while the sketch is edited; the Browser row
# turns the clip off and on; the cloud's points do not change.
# Usage: tools/ui-macos-point-cloud-display-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-point-cloud-display}"
UI_TIMEOUT=600
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/point-cloud-display.json" --save "$files/point-cloud-display.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/point-cloud-display.mitcad-ui \
  ui_run_app point-cloud-display --ui=qt --no-recovery --no-mcp --no-native-dialogs \
  --open "$files/point-cloud-display.mitcad"
ui_expect_log 'Point clouds drawn: Scan 26 points \(1 px, 50% opaque\)' 'the look drawn'
ui_expect_log 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip box on' 'the box clip kept'
ui_expect_log 'Point cloud Scan clip off' 'the clip turned off from the Browser'
ui_expect_log 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip plane on' 'the plane clip kept'
ui_expect_log 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip sketch plane on' 'the sketch plane clip kept'
ui_expect_log 'Point clouds wait for a sketch plane' 'the sketch plane clip waits after the sketch'
ui_expect_log 'TestDriver: done' 'Point Cloud Display through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
