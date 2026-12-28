#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp app/files/FileCommands.cpp
# check-all sources: app/WindowManager.cpp app/MainWindow.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/projection_link.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-picks-restart-off.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-picks-restart-unlinked.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-picks-restart-linked.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-picks.json
# Preferences › Sketch's Link projected geometry by default across a real
# restart of MitCad (mitcad#3928, follow-up of mitcad#3836, GitHub
# mitcad/Mitcad#1337), in the Floating and the Docked layout, three runs
# of MitCad each on the design tools/ui-scripts/sketch-project-picks.json
# makes, sharing the test's settings folder:
#   1. sketch-project-picks-restart-off.mitcad-ui: the setting turned off,
#      then File › Exit: MitCad quits.
#   2. sketch-project-picks-restart-unlinked.mitcad-ui, a new MitCad: the
#      setting shows off and Project's pick keeps its place, its source
#      remembered; the setting on again, the design saved, File › Exit.
#   3. sketch-project-picks-restart-linked.mitcad-ui, a new MitCad: the
#      setting shows on and Project's pick follows its source.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-project-picks-restart-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-project-picks-restart.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
ui_start_display

# run_once LAYOUT SCRIPT QUITS [app arguments]: one MitCad with the input
# script tools/ui-scripts/sketch-project-picks-restart-SCRIPT.mitcad-ui on a
# new copy of the design; QUITS: whether the script ends with MitCad
# quitting by File › Exit before the driver's end.
run_once() {
  local layout=$1 script=$2 quits=$3
  shift 3
  local files=$work/$layout-$script
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-project-picks-restart-$script.mitcad-ui
  "$cli" run "$here/ui-scripts/sketch-project-picks.json" --save "$files/project-picks.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/project-picks.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout, $script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout, $script: MitCad failed"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$layout, $script: a failed driver step"; exit 1; }
  if [ "$quits" = quits ]; then
    grep -q 'TestDriver: done' "$UI_LOG" && ui_fail "$layout, $script: the driver reached its end: MitCad did not quit"
    ui_expect_log 'Document windows closed: empty process registry' "$layout, $script: MitCad quit by File › Exit"
  else
    ui_expect_log 'TestDriver: done' "$layout, $script: the driver's steps ran"
  fi
}

# restart LAYOUT [app arguments]: the three runs in one layout. The last
# run leaves the setting on, as the next layout's first run expects it.
restart() {
  local layout=$1
  shift
  echo "=== Link projected geometry by default across a restart, $layout"
  run_once "$layout" off quits "$@"
  ui_expect_log 'Preferences: link projected geometry by default off' "$layout: the setting turned off"
  run_once "$layout" unlinked quits "$@"
  ui_expect_log 'Closed Project after 1' "$layout: after the restart, Project's pick unlinked"
  ui_expect_log 'Preferences: link projected geometry by default on' "$layout: the setting turned on again"
  run_once "$layout" linked ends "$@"
  ui_expect_log 'Closed Project after 1' "$layout: after the restart, Project's pick linked"
}

restart "Floating" --chrome=floating
if ui_layout_part docked; then
  restart "Docked" --chrome=docked
fi
ui_finish 'UI sketch Project picks: the setting across a restart'
