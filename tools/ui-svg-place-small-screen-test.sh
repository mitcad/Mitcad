#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSvgPlace.cpp app/files/MainWindowFiles.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp core/sketch/src/svg.rs core/model-api/src/sketch.rs
# check-all sources: core/model/data/svg/logo.svg tools/ui-scripts/svg-place.mitcad-ui
# check-all sources: app/framework/TestDriver.cpp
# Insert SVG's placement panel by its handles (mitcad#5709, mitcad#5901,
# mitcad#5904) on the Windows build VM's screen, 1024 x 768 (mitcad#6351):
# the shared steps tools/ui-scripts/svg-place.mitcad-ui with the test
# drawing core/model/data/svg/logo.svg (100 x 60 mm) in a new design, as
# tools/ui-windows-svg-place-test.ps1 runs them on Windows, in the Docked
# and the Floating layout: a corner dragged keeps the opposite one, the
# middle's square dragged moves the drawing, OK inserts it there in one undo
# step. The handles lie beside the panel and the cards in the small view.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-svg-place-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
UI_SCREEN_WIDTH=1024
UI_SCREEN_HEIGHT=768
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-svg-place-small-screen.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/svg-place.mitcad-ui
ui_start_display
for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  echo "=== The $layout layout on a screen of 1024 x 768"
  # The drawing and the picture of each layout in a folder of its own.
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$root/core/model/data/svg/logo.svg" "$MITCAD_TEST_WORK/logo.svg" || { ui_fail 'the test drawing'; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$layout"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Insert SVG placement driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed or the application ended ($layout)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Insert SVG panel opened: 100 x 60 mm' "$layout: the panel, for a new sketch"
  ui_expect_log 'Manipulator Insert SVG scale dragged to ' "$layout: a corner's handle dragged, the opposite corner kept"
  ui_expect_log 'Manipulator Insert SVG x+y dragged to ' "$layout: the middle's square dragged, the drawing with it"
  ui_expect_log 'Inserted logo.svg into Sketch1: ' "$layout: OK inserts the drawing where the drag left it"
  ui_expect_log 'Undo: Insert logo.svg' "$layout: one undo step takes it back"
  ui_expect_log 'TestDriver: done' "$layout: Insert SVG placed by its handles"
done
ui_finish 'UI Insert SVG placement on a small screen'
