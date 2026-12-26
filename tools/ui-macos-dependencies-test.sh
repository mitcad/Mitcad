#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependenciesDialog.hpp
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineWidget.cpp
# check-all sources: core/model-commands/src/document/dependencies.rs core/model-api/src/dependencies.rs tools/cli
# check-all sources: tools/ui-scripts/dependencies.mitcad-ui tools/ui-scripts/dependencies.json
# Dependencies… (mitcad#5752, GitHub mitcad/Mitcad#1809; mitcad#5799) on
# macOS, through the test driver (tools/ui-scripts/dependencies.mitcad-ui,
# the same script as the Linux and Windows tests'), in the Floating and the
# Docked layout of the shared Qt UI: from Extrude1's Timeline cell, Body1's
# Browser row and the view's menu on a face of Body1, the window lists
# Sketch1 above Extrude1 and Fillet1 below it, highlights the chosen row
# and ends the highlight when it closes; an Undo and a recompute while it
# is open leave no row and no highlight of an object that is gone; the
# same from the History list's row. Nothing is undone or added.
# Usage: tools/ui-macos-dependencies-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-dependencies}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/dependencies.json" --save "$UI_OUT/files/dependencies.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$UI_OUT/files/dependencies.mitcad" "$UI_OUT/files/dependencies-$1.mitcad"
  MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_INPUT=$here/ui-scripts/dependencies.mitcad-ui \
    ui_run_app "dependencies-$1" --ui=qt --no-recovery --no-mcp "--chrome=$1" \
    --open "$UI_OUT/files/dependencies-$1.mitcad"
  ui_expect_log 'Dependencies of Extrude1: 1 parent[(]s[)], 1 child[(]ren[)]' "Extrude1's parents and children ($1)"
  ui_expect_log 'Dependencies highlight cleared' "the highlight ends with the window ($1)"
  ui_expect_log 'Context menu Inspect: .*Dependencies…' "the view's menu on a face offers it in Inspect ($1)"
  ui_expect_log 'Dependencies of Extrude1: 1 parent[(]s[)], 2 child[(]ren[)]' "Fillet2 listed before the Undo ($1)"
  ui_expect_log 'Dependencies refreshed: the design changed' "the window read the design again after the Undo and the recompute ($1)"
  ui_expect_log 'Timeline presentation: history list' "the History list's row ($1)"
  ui_expect_log 'TestDriver: done' "Dependencies… from the Timeline, the Browser, the view, the History list, with an Undo and a recompute ($1)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($1)"
}

run_layout floating
run_layout docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt dependencies'
