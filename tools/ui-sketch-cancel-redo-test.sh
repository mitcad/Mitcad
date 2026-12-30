#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowSketchCancel.cpp
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/Sketch3dPalette.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/Command.hpp
# check-all sources: app/framework/UiSizes.hpp app/framework/MessageBand.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document.rs core/model-api/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-cancel-redo.mitcad-ui tools/ui-scripts/sketch-cancel.json
# Finish Sketch and Cancel Sketch kept apart, and the Redo button of Cancel
# Sketch's message (mitcad#4622), through the real UI in the Floating and
# the Docked layout: the input script
# tools/ui-scripts/sketch-cancel-redo.mitcad-ui on the design that
# mitcad-cli makes from tools/ui-scripts/sketch-cancel.json. 12 px between
# the two under the Sketch Palette, the 3D Sketch Palette and on the
# toolbar; Cancel Sketch from the palette, the toolbar, the 3D palette and
# the context menu offers Redo, which brings back an edited 2D sketch, a
# 3D sketch and a new sketch as Finish Sketch leaves them; Redo from
# elsewhere withdraws the button; a sketch left unchanged offers none.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-cancel-redo-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-cancel-redo.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-cancel-redo.mitcad-ui
ui_start_display

# redo_run NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
redo_run() {
  local name=$1
  shift
  echo "=== Cancel Sketch and Redo, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sketch-cancel.json" --save "$files/cancel.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/cancel.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Cancel Sketch Redo driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Sketch footer palette gap 12' "$name: 12 px between Finish Sketch and Cancel Sketch under the Sketch Palette"
  ui_expect_log 'Sketch footer sketch3d gap 12' "$name: 12 px between them under the 3D Sketch Palette"
  ui_expect_log 'Ribbon button gap sketch.finish sketch.cancel 12' "$name: 12 px between them on the toolbar"
  ui_expect_log 'Cancel Sketch Redo: Edit Sketch1' "$name: the message's Redo brings the edit back"
  ui_expect_log 'Cancel Sketch: Redo withdrawn, Edit Sketch1 is no longer the next Redo' \
    "$name: Redo from elsewhere withdraws the message's button"
  ui_expect_log 'Redo: Edit 3DSketch1' "$name: the 3D sketch's edit back from the message"
  ui_expect_log 'Sketch cancelled: Sketch1, 0 step(s) taken back' "$name: an unchanged sketch left without Redo"
  ui_expect_log 'TestDriver: done' "$name: Cancel Sketch's Redo and the gaps checked"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  redo_run "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  redo_run "Docked" --chrome=docked
fi
ui_finish 'UI sketch Cancel Redo'
