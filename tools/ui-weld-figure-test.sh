#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WeldCommands.cpp app/commands/WeldFigure.cpp app/commands/WeldFigure.hpp
# check-all sources: app/framework/NoteFigure.cpp app/framework/NoteFigure.hpp app/framework/NoteRow.cpp
# check-all sources: core/model/src/features/weld.rs core/model/src/document.rs tools/cli
# check-all sources: tools/ui-scripts/weld-figure.mitcad-ui tools/ui-scripts/weld-figure.json
# The Weld panel's figure and sizes (mitcad#6571, GitHub mitcad/Mitcad#1915)
# through the real UI, the shared input script
# tools/ui-scripts/weld-figure.mitcad-ui in the Floating and the Docked layout,
# on the design mitcad-cli makes of tools/ui-scripts/weld-figure.json: the
# figure changes with Type, in light and dark; a fillet by z1, z2 and s and a
# groove by s, Beta1, Beta2, g1 and g2 (mitcad#6702), what follows from them
# shown and updated, the beads' volumes; a groove saved with its included angle
# and one root gap opened with half of it on each side; the beads WeldBody5 and
# WeldBody6 in the Browser. The pictures are kept in MITCAD_UI_LOG_DIR when the
# check gives one, else in build/ (overwritten by the next run). Qt's GTK
# platform theme gives the palettes, as in ui-blend-curve-ends-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-weld-figure-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
pictures=${MITCAD_UI_LOG_DIR:-$root/build}/ui-weld-figure-pictures
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_INPUT=$here/ui-scripts/weld-figure.mitcad-ui
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Weld figure, $layout"
  work=$pictures/$layout
  mkdir -p "$work"
  # Without the design locks of a run stopped while its design was open (mitcad#6030).
  ui_clear_design_locks "$work"
  file=$work/weld-figure.mitcad
  "$cli" run "$here/ui-scripts/weld-figure.json" --save "$file" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design ($layout)"; exit 1; }
  export MITCAD_TEST_WORK=$work
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$layout" --open "$file"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the weld figure driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Panel Weld figure figure: stake: Width, Width' "$layout: the figure changes with Type"
  ui_expect_log 'Added weld (Fillet)' "$layout: a fillet by z1, z2 and s"
  ui_expect_log 'Edited F5' "$layout: a groove by s, Beta1, Beta2, g1 and g2"
  ui_expect_log 'TestDriver: quit' "$layout: the figure, the sizes and the beads' names"
  for type in fillet groove; do
    cmp -s "$work/weld-figure-$type-light.png" "$work/weld-figure-$type-dark.png" &&
      ui_fail "$layout: the $type figure's dark picture is the same as the light one"
  done
done
echo "ok   the pictures in $pictures"
ui_finish 'UI Weld figure'
