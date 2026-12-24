#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/resources/layout/default.json app/icons tools/cli
# check-all sources: core/drafting/src/command core/drafting/src/constraint core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Sketch Mode's circle, arc, radius and angle on the Model tab
# (mitcad#6203), the shared steps
# tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui of
# tools/ui-drafting-sketch-mode-curves-test.sh: Equal, a radius and an
# angle, Esc in the middle of a tool, Undo and Redo, saved, opened again
# and the radius edited.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-sketch-mode-curves-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
for layout in floating; do
  export MITCAD_TEST_WORK=$UI_OUT/files-$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$cli" run "$here/ui-scripts/drafting-sketch-mode.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
  MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-mode-curves.mitcad-ui \
    ui_run_app "drafting-sketch-mode-curves-$layout" --ui=qt --chrome="$layout" --no-recovery --no-mcp \
    --open "$MITCAD_TEST_WORK/drafting.mitcad"
  ui_expect_log '"ended":"cancelled"' "$layout: Esc stopped a tool"
  ui_expect_log '"cmd":"drafting_edit_constraint"' "$layout: the radius edited after the design was opened again"
  ui_expect_log 'TestDriver: done' "$layout: the curves drawn, undone, redone, saved and opened again"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
done
echo 'PASS: Qt drafting Sketch Mode curves'
