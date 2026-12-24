#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PointCloudTools.cpp app/commands/PointCloudTools.hpp
# check-all sources: app/MainWindowPointCloudDisplay.cpp app/MainWindowPointClouds.cpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PointCloudDisplay.cpp app/view/PointCloudDisplay.hpp app/view/PointCloudView.cpp
# check-all sources: app/view/PointClouds.cpp app/view/PointClouds.hpp
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentHost.hpp
# check-all sources: tools/ui-scripts/point-cloud-display.mitcad-ui tools/ui-scripts/point-cloud-display.json tools/cli
# Point Cloud Display (mitcad#3533) through the real UI, the shared input
# script tools/ui-scripts/point-cloud-display.mitcad-ui (also run by
# tools/ui-windows-point-cloud-display-test.ps1 and
# tools/ui-macos-point-cloud-display-test.sh) on the design mitcad-cli makes
# of tools/ui-scripts/point-cloud-display.json: a block, a placed
# component with a sketch, an inclined construction plane and a cloud of
# 26 points. The panel from the cloud's Browser row sets point size,
# opacity and colors; its clip keeps the points in a box (typed and
# dragged), about a face, an origin plane and the inclined plane, and
# about the placed component's sketch plane while the sketch is edited
# (a line drawn meanwhile); the Browser row turns the clip off and on,
# also in the sketch; the design, its undo depth and the cloud's points do
# not change. The view's pictures stay in the work folder
# (build/ui-point-cloud-display, overwritten by the next run; the sketch's
# is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-point-cloud-display-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-point-cloud-display
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/point-cloud-display.mitcad
"$cli" run "$here/ui-scripts/point-cloud-display.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the block, the component and the scan"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/point-cloud-display.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$file"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "point cloud display driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Point clouds drawn: Scan 26 points (1 px, 50% opaque)' 'the look drawn'
ui_expect_log 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip box on' 'the box clip kept'
ui_expect_log 'Point cloud Scan clip off' 'the clip turned off from the Browser'
ui_expect_log 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip plane on' 'the plane clip kept'
ui_expect_log 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip sketch plane on' 'the sketch plane clip kept'
ui_expect_log 'Point clouds wait for a sketch plane' 'the sketch plane clip waits after the sketch'
ui_expect_log 'TestDriver: done' 'Point Cloud Display through the UI'
grep -q '"Scan"' "$file" || ui_fail "the cloud is not in the design file"
echo "ok   the cloud is in the design file as it was made"
for picture in box face inclined sketch; do
  [ -s "$work/point-cloud-display-$picture.png" ] || ui_fail "no picture point-cloud-display-$picture.png"
done
echo "ok   pictures: $work/point-cloud-display-*.png"
[ -n "$shot" ] && cp "$work/point-cloud-display-sketch.png" "$shot"
ui_finish 'UI point cloud display test'
