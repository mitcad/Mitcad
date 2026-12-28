#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/resources/layout/default.json app/icons tools/cli
# check-all sources: core/drafting/src/command core/drafting/src/constraint core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-sketch-mode.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Sketch Mode on the Model tab (mitcad#5926) through the real UI, the
# input script tools/ui-scripts/drafting-sketch-mode.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-sketch-mode.json:
# Drawing1, its model space empty): Sketch Mode from the Drafting tab's
# Draw group shows the Sketch Mode tab; a line drawn, made horizontal and
# dimensioned from its buttons, the dimension annotational; Finish Sketch
# shows the Drafting tab, where the dimension's label is double-clicked
# and its value edited; Sketch Mode again, and a sheet's tab ends it. Once
# in the Floating layout and once in the Docked one (mitcad#6203). Also run
# by tools/ui-windows-drafting-sketch-mode-test.ps1 and
# tools/ui-macos-drafting-sketch-mode-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-sketch-mode-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-sketch-mode.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-mode.mitcad-ui
ui_start_display
ui_icons_only

# sketch_mode LAYOUT: the script's steps in one layout, on a new copy of
# the design in a folder of its own.
sketch_mode() {
  local layout=$1
  echo "=== Sketch Mode, $layout"
  local files=$work/$layout
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/drafting-sketch-mode.json" --save "$files/drafting.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$files/drafting.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: drafting sketch mode driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Ribbon groups of SKETCH MODE: CREATE, MODIFY, CONSTRAINTS, FINISH SKETCH' "$layout: the Sketch Mode tab shows its groups"
  ui_expect_log 'Drafting Sketch Mode: on' "$layout: Sketch Mode started from the Drafting tab"
  ui_expect_log 'Drafting command from the toolbar: sketch_dimension' "$layout: Dimension's button started the command"
  ui_expect_log 'Drafting Sketch Mode: off' "$layout: Finish Sketch and the sheet's tab ended Sketch Mode"
  ui_expect_log 'TestDriver: done' "$layout: the line was drawn, constrained, dimensioned and edited"
}

sketch_mode floating
if ui_layout_part docked; then
  sketch_mode docked
fi
ui_finish "UI drawing Model tab's Sketch Mode"
