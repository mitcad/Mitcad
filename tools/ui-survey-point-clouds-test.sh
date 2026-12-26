#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PointCloudTools.cpp app/commands/PointCloudTools.hpp app/MainWindowPointClouds.cpp
# check-all sources: app/MainWindowJobs.cpp app/WindowManager.cpp app/framework/ComputeProgress.cpp
# check-all sources: core/model-leaves/src/point_cloud_store.rs core/model-leaves/src/point_cloud_files.rs
# check-all sources: core/model/src/document/point_clouds.rs core/model-commands/src/document/point_cloud_terrain.rs
# check-all sources: core/model-leaves/src/point_cloud_tools/terrain.rs core/model-api/src/point_clouds.rs
# check-all sources: tools/ui-scripts/survey-point-clouds.mitcad-ui tools/ui-scripts/survey-point-clouds.json
# check-all sources: tools/ui-scripts/survey-point-clouds-ply.py tools/cli
# Survey point clouds (mitcad#3434) through the real UI, the input script
# tools/ui-scripts/survey-point-clouds.mitcad-ui on the design mitcad-cli
# makes of tools/ui-scripts/survey-point-clouds.json (a 4 m square sketch on
# XY) and a generated survey scan (tools/ui-scripts/survey-point-clouds-ply.py):
# Insert > Point Cloud with All Points, its progress counting the megabytes
# read and its Cancel, then the insert; Extract Contours and Terrain Volume
# with the square as their boundary; the design closed without saving,
# after which the point data folder holds no file of the import.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-survey-point-clouds-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-survey-point-clouds
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/survey-point-clouds.mitcad
"$cli" run "$here/ui-scripts/survey-point-clouds.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the boundary sketch"; exit 1; }
export SURVEY_PLY=$work/survey.ply
python3 -I "$here/ui-scripts/survey-point-clouds-ply.py" "$SURVEY_PLY" ||
  { echo "FAIL: the survey scan was not written"; exit 1; }
# The point data folder of this run only (in the test's own cache).
export MITCAD_POINT_DATA_DIR=$UI_CACHE/point-data
# The insert waits at each batch of the file it reads, so that its progress
# dialog shows and its Cancel can be pressed.
export MITCAD_TEST_RECOMPUTE_DELAY_MS=insert_point_cloud=400
export MITCAD_TEST_INPUT=$here/ui-scripts/survey-point-clouds.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$file"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "survey point clouds driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Computing insert_point_cloud: [0-9]+ of [0-9]+, Megabytes read' 'the progress counts the megabytes read'
ui_expect_log 'Computing insert_point_cloud cancelled after ' 'the insert cancelled'
ui_expect_log 'Inserted point cloud from survey.ply, all points' 'the full import inserted'
ui_expect_log 'Extracted contours of point cloud PointCloud1 every 400 mm, cell 500 mm, inside 1 profile' 'the contours inside the sketch'
ui_expect_log 'Inspect Terrain Volume: above 4000000000.0 mm3' 'the volume inside the sketch'
ui_expect_log 'Point data swept: 1 file' 'the unsaved import swept'
ui_expect_log 'TestDriver: done' 'survey point clouds through the UI'
left=$(find "$MITCAD_POINT_DATA_DIR" -name '*.mcpoints*' 2> /dev/null | wc -l)
[ "$left" -eq 0 ] || ui_fail "$left point data file(s) left in the point data folder"
echo "ok   no point data left behind"
ui_finish 'UI survey point clouds test'
