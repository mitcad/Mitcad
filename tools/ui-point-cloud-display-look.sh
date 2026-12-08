#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Pictures of Point Cloud Display (mitcad#3533) in the Floating and the
# Docked layout: a one-off visual check for the ticket, not a recurring
# test (its name is not ui-*-test.sh, so no check picks it up). The steps
# tools/ui-scripts/point-cloud-display-look.mitcad-ui on the design
# mitcad-cli makes of tools/ui-scripts/point-cloud-display.json (a block, a
# placed component with a sketch and a cloud of 26 points), once in each
# layout; the pictures (listed in the input script) go to <dir>/floating
# and <dir>/docked, each run's log beside them as look.log.
#
# What to look for: the panel's rows (Point Size, Colors, Opacity %, Clip
# Points, Clip To, the box's six values) fit the card in both layouts; the
# clip box's edges and arrows round the kept points; the points one pixel
# and fainter; in the sketch only the points near its plane, and every
# point again after Show All Points.
#
# Then the 1 and 0.5 pixel comparison (mitcad#3761): the point sizes test
# (ui-point-cloud-point-sizes-test.sh) at device pixel ratio 1 and 2, its
# frames in <dir>/sizes/ratio-1 and ratio-2 (point-sizes-none, -1, -0.5
# and -2.png) and its record (the size given to the renderer, the GL
# context's point size range, each lone point's device and logical pixels,
# the frames' differences) printed at the end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-point-cloud-display-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
DIR=${1:?usage: tools/ui-point-cloud-display-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
file=$DIR/point-cloud-display.mitcad
"$cli" run "$here/ui-scripts/point-cloud-display.json" --save "$file" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; echo "FAIL: mitcad-cli: the block, the component and the scan"; exit 1; }
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/point-cloud-display-look.mitcad-ui
ui_start_display
for layout in floating docked; do
  echo "--- The ${layout^} layout"
  mkdir -p "$DIR/$layout"
  export MITCAD_TEST_WORK=$DIR/$layout
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$layout" --open "$file"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "point cloud display look driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  cp -f "$UI_LOG" "$DIR/$layout/look.log"
  ui_expect_log 'TestDriver: done' "the pictures were taken ($layout)"
  for picture in "$DIR/$layout"/point-cloud-display-*.png; do
    echo "ok   $picture"
  done
  ui_stop_app
done
echo "--- The 1 and 0.5 pixel comparison"
# Its own Xvfb at each ratio (UI_SCALE), so not with this run's.
env -u UI_SCALE -u QT_SCALE_FACTOR bash "$here/ui-point-cloud-point-sizes-test.sh" "$DIR/sizes" ||
  { ui_fail "the point sizes were not recorded"; exit 1; }
ui_finish "Point Cloud Display look pictures in $DIR"
