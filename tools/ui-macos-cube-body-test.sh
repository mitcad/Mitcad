#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/CubeBody.cpp app/view/CubeBody.hpp app/view/ViewController.cpp
# check-all sources: app/view/CubeBodyKeep.cpp app/view/CubeBodyKeep.hpp app/view/CubeBodyChoice.cpp app/view/CubeBodyChoice.hpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp tools/ui-scripts/cube-body.mitcad-ui
# A body of the open design as the orientation cube (mitcad#5825,
# mitcad#5886) in the macOS VM through the Qt frontend, as
# tools/ui-cube-body-test.sh does on Linux, with the same shared steps
# (tools/ui-scripts/cube-body.mitcad-ui) on a new design of two boxes, in the
# Floating and the Docked layout: Use Body as Orientation Cube… and Restore
# Orientation Cube in the cube's menu; the chosen body's regions turn the
# view in the orthographic and the perspective view, at 150 % and at 75 %
# (hover, a click, a drag orbit, the menu); another body replaces it, its
# edit shows, Restore gives the cube back, a deleted body leaves its last
# copy; a body of a turned and moved component lies in the corner as the
# design shows it; another design's window and another design in the same
# window (mitcad#6049) show the same body until Restore (mitcad#6379).
# Each layout starts from its own empty settings, as on a first start.
# Usage: tools/ui-macos-cube-body-test.sh <app> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo "usage: $0 <app> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=300
export MITCAD_LOG_ORIENTATION_CUBE=1

for chrome in floating docked; do
  echo "--- $chrome"
  export MITCAD_SETTINGS_DIR=$UI_ROOT/settings-$chrome
  export MITCAD_TEST_WORK=$UI_OUT/$chrome
  mkdir -p "$MITCAD_SETTINGS_DIR" "$MITCAD_TEST_WORK"
  MITCAD_TEST_INPUT=$here/ui-scripts/cube-body.mitcad-ui ui_run_app "cube-body-$chrome" --ui=qt --no-recovery \
    --no-mcp "--chrome=$chrome"
  ui_expect_log '^Orientation cube body choice canceled$' "$chrome: Cancel in the body dialog"
  ui_expect_log '^Orientation cube body chosen: Body1$' "$chrome: Body1 in the cube's place"
  ui_expect_log '^Orientation cube body chosen: Body2$' "$chrome: Body2 replaced it"
  ui_expect_log '^Orientation cube restored \(from the menu\)$' "$chrome: Restore Orientation Cube"
  ui_expect_log '^Orientation cube size 75 %$' "$chrome: the body at 75 %"
  ui_expect_log '^Orientation cube hover front$' "$chrome: the body's front region hovered"
  ui_expect_log '^Orientation cube body chosen: TurnedBody$' "$chrome: a body of a turned component"
  ui_expect_log '^Orientation cube body extent: x 0\.44, y 0\.87, z 0\.22$' \
    "$chrome: the turned component's body in the design's axes"
  ui_expect_log '^TestDriver: done' "$chrome: the steps completed"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: no failed driver assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
done
echo 'PASS: Qt: a body as the orientation cube'
