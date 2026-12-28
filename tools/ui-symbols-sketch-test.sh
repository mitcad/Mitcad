#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/sketch/SketchSymbols.cpp app/sketch/SketchController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/GlassCard.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/symbols core/drafting/src/symbols.rs core/sketch/src/symbol_blocks.rs core/model/src/symbol_library.rs
# check-all sources: core/model-commands/src/document/symbols.rs core/model-api/src/symbols.rs
# check-all sources: tools/ui-scripts/symbols-sketch.mitcad-ui tools/ui-scripts/symbols-sketch.json
# check-all sources: tools/ui-scripts/symbols-sketch-look.mitcad-ui
# The Symbol Library in a sketch (mitcad#6225) through the real UI, the shared input
# script tools/ui-scripts/symbols-sketch.mitcad-ui (also run by
# tools/ui-windows-symbols-sketch-test.ps1 and
# tools/ui-macos-symbols-sketch-test.sh) on the design that mitcad-cli makes
# (tools/ui-scripts/symbols-sketch.json), in the Floating and the Docked
# layout, each with an empty My Library of its own:
# Export as Symbol into My Library and This Design, Add
# Symbol's card, the quick search by its key, a library's symbol replaced and
# the placed ones updated from the right-click menu, and the Symbol Library
# window (rename, group, copy, delete, one file out and in).
# My Library's files are there after the app has ended.
# With MITCAD_TEST_LOOK_DIR the steps' pictures go there, and
# tools/ui-scripts/symbols-sketch-look.mitcad-ui adds the dark theme's (Qt's
# GTK platform theme: the generic one has no dark scheme).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-symbols-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own data folder, which ui_cleanup takes away.
work=$UI_DATA/symbols-sketch
export MITCAD_TEST_INPUT=$here/ui-scripts/symbols-sketch.mitcad-ui
look=${MITCAD_TEST_LOOK_DIR:-}
if [ -n "$look" ]; then
  mkdir -p "$work"
  cat "$MITCAD_TEST_INPUT" "$here/ui-scripts/symbols-sketch-look.mitcad-ui" > "$work/look.mitcad-ui"
  export MITCAD_TEST_INPUT=$work/look.mitcad-ui QT_QPA_PLATFORMTHEME=gtk3
  unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
fi
ui_start_display

# symbols LAYOUT: the script's steps in one layout, on a new copy of the
# design and with a My Library of its own.
symbols() {
  local layout=$1
  echo "=== The Symbol Library in a sketch, $layout"
  local files=$work/$layout
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files MITCAD_PRINT_LIBRARY_DIR=$files/library
  [ -z "$look" ] || export MITCAD_TEST_LOOK_DIR=$look/$layout
  "$cli" run "$here/ui-scripts/symbols-sketch.json" --save "$files/slots.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery --chrome="$layout" --open "$files/slots.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Export as Symbol saved: Angle in my' "$layout: Export as Symbol saved the outline in My Library"
  ui_expect_log 'Placed symbol my:' "$layout: the symbol of My Library placed in the sketch"
  ui_expect_log 'Placed symbol mitcad:el-lamp in Sketch1' "$layout: the quick search placed the lamp"
  ui_expect_log 'Update from Library in Sketch1: updated' "$layout: Update from Library changed the placed ones"
  ui_expect_log 'Symbol Library import: done' "$layout: the library written as a file and read back"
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
ui_finish 'UI Symbol Library in a sketch'
