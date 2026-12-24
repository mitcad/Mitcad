#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSvgPlace.cpp app/files/MainWindowFiles.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp core/sketch/src/svg.rs core/model-api/src/sketch.rs
# check-all sources: core/model/data/svg/logo.svg tools/ui-scripts/svg-place.mitcad-ui
# Insert SVG's placement panel by its handles (mitcad#5709, mitcad#5901,
# mitcad#5904) in the Qt frontend on macOS: the shared steps
# tools/ui-scripts/svg-place.mitcad-ui with the test drawing
# core/model/data/svg/logo.svg (100 x 60 mm) in a new design. At Scale 0.5 a
# corner dragged keeps the opposite one; the middle's square dragged moves
# Lower left at X and Y by the dragged distance, every corner's knob at its
# corner; OK inserts the drawing there in one undo step. In the Docked and
# the Floating layout, as tools/ui-windows-svg-place-test.ps1 (Windows);
# Linux: tools/ui-svg-test.sh and tools/ui-svg-place-*-test.sh.
# Usage: bash tools/ui-macos-svg-place-test.sh <app> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 1 ] || [ $# -gt 2 ]; then
  echo "usage: $0 <app> [out directory]" >&2
  exit 2
fi
ui_init "$1" "${2:-ui-macos-svg-place}"
ui_fixture_documents
UI_TIMEOUT=300
for chrome in docked floating; do
  # The drawing and the picture of each layout in a folder of its own.
  export MITCAD_TEST_WORK=$UI_OUT/files/$chrome
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$root/core/model/data/svg/logo.svg" "$MITCAD_TEST_WORK/logo.svg" ||
    { echo 'FAIL: the test drawing' >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/svg-place.mitcad-ui \
    ui_run_app "svg-place-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome=$chrome
  ui_expect_log '^Insert SVG panel opened: 100 x 60 mm, .*, into a new sketch$' "$chrome: the panel, for a new sketch"
  ui_expect_log '^Manipulator Insert SVG scale dragged to ' "$chrome: a corner's handle dragged, the opposite corner kept"
  ui_expect_log '^Manipulator Insert SVG x[+]y dragged to ' "$chrome: the middle's square dragged, the drawing with it"
  ui_expect_log '^Inserted logo[.]svg into Sketch1: ' "$chrome: OK inserts the drawing where the drag left it"
  ui_expect_log '^Undo: Insert logo[.]svg$' "$chrome: one undo step takes it back"
  ui_expect_log 'TestDriver: done' "$chrome: Insert SVG placed by its handles"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: all assertions passed"
  ui_expect_no_log 'OCCT view event failed' "$chrome: no view event failed"
  ui_expect_no_log 'Recompute failed' "$chrome: no recompute failed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: Insert SVG placement; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: Insert SVG placement; evidence in $UI_OUT"
