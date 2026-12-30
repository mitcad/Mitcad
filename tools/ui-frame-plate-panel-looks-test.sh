#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildFramePlateCommand.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandSession.cpp app/icons/build-frame-plate.svg tools/cli
# check-all sources: tools/ui-scripts/frame-plate-panel-looks.mitcad-ui tools/ui-scripts/build-frame-plate.json
# Frame Plate's panel in each of its four types (mitcad#7286) through the
# real UI, the input script
# tools/ui-scripts/frame-plate-panel-looks.mitcad-ui: the rows each type
# has, and a picture of the window with a plate of that type previewed, in
# the Floating and the Docked layout, light and dark (sixteen pictures).
# They are kept in MITCAD_UI_LOG_DIR when the check gives one, else in
# build/ (overwritten by the next run). Qt's GTK platform theme gives the
# palettes, as in ui-weld-figure-test.sh. One app start per layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-frame-plate-panel-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
pictures=${MITCAD_UI_LOG_DIR:-$root/build}/ui-frame-plate-panel-pictures
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_INPUT=$here/ui-scripts/frame-plate-panel-looks.mitcad-ui
ui_start_display

for layout in floating docked; do
  echo "=== Frame Plate's panel, $layout"
  work=$pictures/$layout
  mkdir -p "$work"
  # Without the design locks of a run stopped while its design was open (mitcad#6030).
  ui_clear_design_locks "$work"
  file=$work/frame.mitcad
  "$cli" run "$here/ui-scripts/build-frame-plate.json" --save "$file" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design ($layout)"; exit 1; }
  export MITCAD_TEST_WORK=$work
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$layout" --open "$file"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the panel's driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: the panel in each type"
  for type in base end splice gusset; do
    for theme in light dark; do
      [ -s "$work/frame-plate-$type-$theme.png" ] || ui_fail "$layout: no picture of type $type, $theme"
    done
    cmp -s "$work/frame-plate-$type-light.png" "$work/frame-plate-$type-dark.png" &&
      ui_fail "$layout: the dark picture of type $type is the same as the light one"
  done
done
echo "ok   the pictures in $pictures"
ui_finish "UI Frame Plate's panel"
