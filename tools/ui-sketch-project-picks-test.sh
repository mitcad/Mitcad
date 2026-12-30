#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/MainWindow.cpp app/sketch/SketchController.cpp app/sketch/SketchModel.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp
# check-all sources: core/model/src/document/projection_link.rs core/sketch/src/projection_link.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-picks.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-picks.json
# Project applies each pick at once, and Projection Link of projected
# geometry (mitcad#3836, GitHub mitcad/Mitcad#1337), through the real UI, the
# input script tools/ui-scripts/sketch-project-picks.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-project-picks.json), in the
# Floating and the Docked layout: two picks added at once with Project still
# on, the first picked again taken back without what the second uses, Esc
# keeping what was added, Undo and Redo a step each; the context menu's
# Projection Link off and on; Preferences › Sketch's Link projected geometry
# by default off giving a pick that keeps its place and links later; a
# plain right-click and another sketch tool ending Project. The setting is saved.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-project-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-project-picks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-project-picks.mitcad-ui
ui_start_display

# picks NAME [app arguments]: the script's steps in one layout, on a new copy
# of the design in a folder of its own. The script ends with the preference
# on again, as it starts.
picks() {
  local name=$1
  shift
  echo "=== Project picks, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sketch-project-picks.json" --save "$files/project-picks.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/project-picks.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Project picks driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Closed Project after 3' "$name: two picks added and one taken back, Esc keeping them"
  ui_expect_log 'Projection Link off: ' "$name: the context menu's Projection Link turns the link off"
  ui_expect_log 'Sketch right-click: Esc of Project' "$name: a plain right-click ends Project"
  ui_expect_log 'TestDriver: done' "$name: Project's picks applied at once, Projection Link both ways"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  picks "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  picks "Docked" --chrome=docked
fi
ui_finish 'UI sketch Project picks'
