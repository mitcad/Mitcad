#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FormCommands.cpp app/commands/FormCage.cpp app/view/FormCageOverlay.cpp
# check-all sources: app/MainWindowForm.cpp app/framework/CommandSession.cpp core/subdiv core/model-api/src/form.rs
# check-all sources: tools/ui-scripts/form-pick-slide.mitcad-ui
# Edit Form's boxes over the cage, loops and strips by double-clicks, Slide
# Edge and Tab for Display (mitcad#7440) on macOS, as
# tools/ui-form-pick-slide-test.sh on Linux: the shared steps
# tools/ui-scripts/form-pick-slide.mitcad-ui on a cylinder's cage in the Qt
# frontend, in the Floating and the Docked layout.
# Usage: tools/ui-macos-form-pick-slide-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-form-pick-slide-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/form-pick-slide.mitcad-ui \
    ui_run_app "form-pick-slide-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout"
  ui_expect_log '^Form cage double-click: edges 15,16 -> 8 picked$' "$layout: a double-click picks the ring"
  ui_expect_log '^TestDriver: done' "$layout: boxes, loops, Slide Edge and Tab"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Form picks and Slide Edge'
