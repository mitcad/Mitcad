#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/MainWindow.cpp app/sketch/SketchController.cpp app/sketch/SketchModel.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp
# check-all sources: core/model/src/document/projection_link.rs core/sketch/src/projection_link.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-picks.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-picks.json
# Project applies each pick at once, and Projection Link of projected
# geometry (mitcad#3836, mitcad#3929), on macOS in the Qt frontend, where
# Preferences is the Settings window: the input script
# tools/ui-scripts/sketch-project-picks.mitcad-ui of
# tools/ui-sketch-project-picks-test.sh (Linux), unchanged, on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-project-picks.json), in the
# Floating and the Docked layout: two picks added at once with Project still
# on, the first picked again taken back without what the second uses, Esc
# keeping what was added, Undo and Redo a step each; the context menu's
# Projection Link off and on; Settings › Sketch's Link projected geometry
# by default off giving a pick that keeps its place and links later; a
# plain right-click and another sketch tool ending Project. The setting is
# saved and read again by the second layout's run (one settings folder).
# Usage: tools/ui-macos-sketch-project-picks-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-sketch-project-picks-test.sh <app> <mitcad-cli> <output directory>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-project-picks.mitcad-ui

# picks NAME [app arguments]: the script's steps in one layout, on a new copy
# of the design in a folder of its own. The script ends with the preference
# on again, as the next layout starts. A failed layout ends the test, as on
# Linux: the next one would start from what it left.
picks() {
  local name=$1 failures=$UI_FAILURES
  shift
  echo "=== Project picks, $name"
  local files=$UI_OUT/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sketch-project-picks.json" --save "$files/project-picks.mitcad" \
    > "$UI_OUT/setup-$name.log" 2>&1 || {
    cat "$UI_OUT/setup-$name.log" >&2
    exit 1
  }
  ui_run_app "project-picks-$name" --ui=qt --no-recovery --no-mcp "$@" --open "$files/project-picks.mitcad"
  ui_expect_log 'Closed Project after 3' "$name: two picks added and one taken back, Esc keeping them"
  ui_expect_log 'Projection Link off: ' "$name: the context menu's Projection Link turns the link off"
  ui_expect_log 'Sketch right-click: Esc of Project' "$name: a plain right-click ends Project"
  ui_expect_log 'Preferences: link projected geometry by default off' "$name: the preference turned off in the Settings window"
  ui_expect_log 'TestDriver: done' "$name: Project's picks applied at once, Projection Link both ways"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed step"
  if [ "$UI_FAILURES" != "$failures" ]; then
    echo "FAIL: UI sketch Project picks ($name); evidence in $UI_OUT"
    exit 1
  fi
}

picks Floating --chrome=floating
picks Docked --chrome=docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: UI sketch Project picks; evidence in $UI_OUT"
