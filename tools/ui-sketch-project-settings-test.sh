#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/PreferenceLinks.cpp app/MainWindow.cpp
# check-all sources: app/MainWindowPanelHelp.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchPreferences.cpp app/view/ViewController.cpp
# check-all sources: core/model-api/src/sketch.rs core/model/src/document.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-settings.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-settings-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-settings.json
# Project's face outline and Geometry Type settings (mitcad#4700, GitHub
# mitcad/Mitcad#1617 and #1618), through the real UI, on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-project-settings.json), in the
# Floating and the Docked layout, each time in two runs of MitCad:
#   1. tools/ui-scripts/sketch-project-settings.mitcad-ui: the panel's
#      Project the Face's Edges into a Sketch on a Face and Geometry Type,
#      nothing clipped; picks before and after a type change keeping their
#      types, Undo and Redo; Construction (X) before and while Project
#      runs; the box in step with Preferences › Sketch both ways; new
#      sketches on a face with a normal, a construction and no outline.
#   2. tools/ui-scripts/sketch-project-settings-restart.mitcad-ui, a new
#      MitCad: both settings as the first run saved them; set back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-project-settings-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The preference's own default, on (the library turns it off).
export MITCAD_SKETCH_PROJECT_FACE=1
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-project-settings.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
ui_start_display

# run_once LAYOUT SCRIPT [app arguments]: one MitCad with the input script
# tools/ui-scripts/SCRIPT.mitcad-ui on a new copy of the design.
run_once() {
  local layout=$1 script=$2
  shift 2
  local files=$work/$layout-$script
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  "$cli" run "$here/ui-scripts/sketch-project-settings.json" --save "$files/project-settings.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/project-settings.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout, $script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout, $script: MitCad failed"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$layout, $script: a failed driver step"; exit 1; }
  ui_expect_log 'TestDriver: done' "$layout, $script: the driver's steps ran"
}

# settings LAYOUT [app arguments]: both runs in one layout; the second
# leaves the settings as the next layout's first run expects them.
settings() {
  local layout=$1
  shift
  echo "=== Project's settings, $layout"
  run_once "$layout" sketch-project-settings "$@"
  ui_expect_log 'Projected 1 item(s) as construction geometry: ' "$layout: a pick after the type change is construction geometry"
  ui_expect_log 'Project Geometry Type Normal by Construction (X), this run only' "$layout: X while Project runs turns its type"
  ui_expect_log "as construction geometry" "$layout: a new face sketch's outline as construction geometry"
  run_once "$layout" sketch-project-settings-restart "$@"
  ui_expect_log 'Project starts with Geometry Type Construction (saved)' "$layout: after the restart, the saved type"
}

settings "Floating" --chrome=floating
if ui_layout_part docked; then
  settings "Docked" --chrome=docked
fi
ui_finish "UI sketch Project's face outline and Geometry Type settings"
