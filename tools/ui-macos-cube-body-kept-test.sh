#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/CubeBody.cpp app/view/CubeBody.hpp app/view/ViewController.cpp
# check-all sources: app/view/CubeBodyKeep.cpp app/view/CubeBodyKeep.hpp app/view/CubeBodyChoice.cpp app/view/CubeBodyChoice.hpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp tools/ui-scripts/cube-body-kept.json
# check-all sources: tools/ui-scripts/cube-body-kept.mitcad-ui
# check-all sources: tools/ui-scripts/cube-body-kept-restart.mitcad-ui
# check-all sources: tools/ui-scripts/cube-body-kept-restored.mitcad-ui
# The body in the orientation cube's place in its appearance colours, kept
# for every design and over restarts (mitcad#6379), in the macOS VM through
# the Qt frontend, as tools/ui-cube-body-kept-test.sh does on Linux, with the
# same shared steps: three runs of the application with the same settings,
# the second one Docked.
# Usage: tools/ui-macos-cube-body-kept-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
cli=$2
ui_init "$1" "$3"
UI_TIMEOUT=150
export MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/cube-body-kept.mitcad
"$cli" run "$here/ui-scripts/cube-body-kept.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

# run_phase <script> <option>...: one start of the application on the script.
run_phase() {
  local script=$1
  shift
  echo "--- $script"
  MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui ui_run_app "$script" --ui=qt --no-recovery --no-mcp "$@"
  ui_expect_log '^TestDriver: done' "$script: the steps completed"
  ui_expect_no_log 'TestDriver: FAIL' "$script: no failed driver assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
}

run_phase cube-body-kept --chrome=floating --open "$design"
run_phase cube-body-kept-restart --chrome=docked
restored=$(grep -cF 'Orientation cube body: none (the cube)' "$UI_LOG_FILE")
if [ "$restored" != 2 ]; then
  ui_fail "Restore gave the standard cube in $restored windows, not in both"
  exit 1
fi
ui_pass 'Restore Orientation Cube gave the standard cube in both windows'
run_phase cube-body-kept-restored --chrome=floating --open "$design"
echo 'PASS: Qt: the body kept as the orientation cube'
