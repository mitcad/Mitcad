#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/drawings/DrawingWorkspaceSymbols.cpp app/drawings/DrawingWorkspaceDraft.cpp
# check-all sources: app/drawings/DraftCommandLine.cpp app/drawings/DrawingWorkspaceSelectDialogs.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/GlassCard.cpp tools/cli
# check-all sources: core/drafting/src/symbols core/drafting/src/symbols.rs core/drafting/src/command/symbol_cmd.rs
# check-all sources: core/model/src/symbol_library.rs core/model-api/src/symbols.rs core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/symbols-drawing.mitcad-ui tools/ui-scripts/symbols-drawing.json
# check-all sources: tools/ui-scripts/symbols-drawing-look.mitcad-ui
# The Symbol Library in a drawing (mitcad#6225) through the real UI, the shared input
# script tools/ui-scripts/symbols-drawing.mitcad-ui (also run by
# tools/ui-windows-symbols-drawing-test.ps1 and
# tools/ui-macos-symbols-drawing-test.sh) on the design that mitcad-cli makes
# (tools/ui-scripts/symbols-drawing.json), in the Floating and the Docked
# layout, each with an empty My Library of its own:
# on the Model tab and on a sheet Export as Symbol with
# its base point clicked, Add Symbol's card, the command line's SY with the
# quick search and a tag asked, Update from Library in the right-click menu,
# and the Symbol Library window over the drawing.
# My Library's files are there after the app has ended.
# With MITCAD_TEST_LOOK_DIR the steps' pictures go there, and
# tools/ui-scripts/symbols-drawing-look.mitcad-ui adds the dark theme's (Qt's
# GTK platform theme: the generic one has no dark scheme).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-symbols-drawing-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own data folder, which ui_cleanup takes away.
work=$UI_DATA/symbols-drawing
export MITCAD_TEST_INPUT=$here/ui-scripts/symbols-drawing.mitcad-ui
look=${MITCAD_TEST_LOOK_DIR:-}
if [ -n "$look" ]; then
  mkdir -p "$work"
  cat "$MITCAD_TEST_INPUT" "$here/ui-scripts/symbols-drawing-look.mitcad-ui" > "$work/look.mitcad-ui"
  export MITCAD_TEST_INPUT=$work/look.mitcad-ui QT_QPA_PLATFORMTHEME=gtk3
  unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
fi
ui_start_display

# symbols LAYOUT: the script's steps in one layout, on a new copy of the
# design and with a My Library of its own.
symbols() {
  local layout=$1
  echo "=== The Symbol Library in a drawing, $layout"
  local files=$work/$layout
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files MITCAD_PRINT_LIBRARY_DIR=$files/library
  [ -z "$look" ] || export MITCAD_TEST_LOOK_DIR=$look/$layout
  "$cli" run "$here/ui-scripts/symbols-drawing.json" --save "$files/drawing.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery --chrome="$layout" --open "$files/drawing.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Export as Symbol saved: Bracket in design' "$layout: Export as Symbol saved the selection in This Design"
  ui_expect_log '"undo":"Add Symbol in the model space of Drawing1"' "$layout: symbols placed on the Model tab"
  ui_expect_log '"undo":"Add Symbol in the paper space of Sheet1 of Drawing1"' "$layout: a symbol placed on the sheet"
  ui_expect_log 'Symbol search chosen: Contactor and Relay Coil' "$layout: SY and the quick search"
  ui_expect_log 'Export as Symbol saved: Rule in my' "$layout: the sheet's line saved in My Library"
  ui_expect_log 'TestDriver: done' "$layout: every step passed"
  local kept
  kept=$(find "$files/library/symbols" -name '*.json' | wc -l)
  [ "$kept" -eq 2 ] ||
    ui_fail "$layout: My Library holds $kept symbols after the app ended, expected 2"
}

symbols floating
if ui_layout_part docked; then
  symbols docked
fi
ui_finish 'UI Symbol Library in a drawing'
