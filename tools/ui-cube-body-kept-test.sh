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
# for every design and over restarts (mitcad#6379), in three runs of the
# application with the same settings (the restarts are what it checks), the
# second one Docked:
#   1. A red body with a blue face shows red and blue in the corner; another
#      appearance changes the corner; a new design's window shows the same
#      body, whose regions hover and turn the view.
#   2. After a restart the body is back; its design opened, the corner
#      follows it; Restore Orientation Cube gives the standard cube in both
#      windows.
#   3. After another restart the standard cube stays.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-body-kept-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The test's files stay in the git-ignored build folder.
work=$root/build/ui-cube-body-kept
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_LOG_ORIENTATION_CUBE=1
design=$work/cube-body-kept.mitcad
"$cli" run "$here/ui-scripts/cube-body-kept.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
  exit 1
}
ui_start_display

# run_phase <script> <option>...: one start of the application on the script.
run_phase() {
  local script=$1
  shift
  echo "=== $script"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$script: driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$script: the steps completed"
}

run_phase cube-body-kept --chrome=floating --open "$design"
run_phase cube-body-kept-restart --chrome=docked
restored=$(grep -cF 'Orientation cube body: none (the cube)' "$UI_LOG")
[ "$restored" = 2 ] || { ui_fail "Restore gave the standard cube in $restored windows, not in both"; exit 1; }
echo 'ok   Restore Orientation Cube gave the standard cube in both windows'
run_phase cube-body-kept-restored --chrome=floating --open "$design"
ui_finish 'UI cube body kept'
