#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/TestDriverWidgets.cpp app/commands/SketchCommands.cpp
# check-all sources: tools/ui-scripts/sketch-project-pick-list.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-pick-list-wide.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-settings.json
# Project's list of picks and its check box (mitcad#5437, GitHub
# mitcad/Mitcad#1735), through the real UI, on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-project-settings.json):
#   1. tools/ui-scripts/sketch-project-pick-list.mitcad-ui, Floating and
#      Docked, the panel at the width it opens with: the check box centred
#      on its text's first line; the list closed until its ▸, then its top
#      level with its ✕; the ✕'s tooltip, disabled with no row chosen,
#      enabled once one is, removing that row; a row's hover highlighting
#      its source and what its pick added to the open sketch.
#   2. tools/ui-scripts/sketch-project-pick-list-wide.mitcad-ui, Docked,
#      the panel dragged wide: the check box and the list level as above.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-project-pick-list-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-project-pick-list.XXXXXX") || exit 2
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
  "$cli" run "$here/ui-scripts/sketch-project-settings.json" --save "$files/project-pick-list.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/project-pick-list.mitcad"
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

for layout in Floating Docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Project's list of picks, $layout"
  chrome=$(echo "$layout" | tr '[:upper:]' '[:lower:]')
  run_once "$layout" sketch-project-pick-list --chrome="$chrome"
  ui_expect_log 'Panel Project pick geometry remove enabled' "$layout: the ✕ enabled once a row is chosen"
  ui_expect_log 'Project pick in the sketch highlighted: sketch curve c' "$layout: a row's hover highlights what its pick added"
done
echo "=== Project's list of picks, Docked and wide"
if ui_layout_part docked; then
  run_once Docked sketch-project-pick-list-wide --chrome=docked
  ui_expect_log 'TestDriver: widgets level: ' "Docked and wide: the list and the check box level"
fi
ui_finish "UI sketch Project's list of picks and its check box"
