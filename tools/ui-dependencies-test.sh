#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependenciesDialog.hpp
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineWidget.cpp
# check-all sources: core/model-commands/src/document/dependencies.rs core/model-api/src/dependencies.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/dependencies.mitcad-ui tools/ui-scripts/dependencies.json
# Dependencies… (mitcad#5752, GitHub mitcad/Mitcad#1809; mitcad#5799)
# through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/dependencies.json): from Extrude1's Timeline cell, from
# Body1's Browser row and from the view's menu on a face of Body1, the
# window lists Sketch1 above Extrude1 and Fillet1 below it, highlights the
# chosen row and ends the highlight when it closes; Find in Timeline finds
# the feature. An Undo and a recompute while the window is open leave no
# row and no highlight of an object that is gone. The same from the
# History list's row. Nothing is undone or added. The steps are
# tools/ui-scripts/dependencies.mitcad-ui, run in the Floating and the
# Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-dependencies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-dependencies.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/dependencies.mitcad-ui
"$cli" run "$here/ui-scripts/dependencies.json" --save "$work/dependencies.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/dependencies.mitcad" "$work/dependencies-$1.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/dependencies-$1.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "dependencies driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Dependencies of Extrude1: 1 parent(s), 1 child(ren)' "Extrude1's parents and children ($1)"
  ui_expect_log 'Dependencies highlight cleared' "the highlight ends with the window ($1)"
  ui_expect_log 'Dependencies of Extrude1: 1 parent(s), 2 child(ren)' "Fillet2 listed before the Undo ($1)"
  ui_expect_log 'Dependencies refreshed: the design changed' "the window read the design again after the Undo and the recompute ($1)"
  ui_expect_log 'Timeline presentation: history list' "the History list's row ($1)"
  ui_expect_log 'TestDriver: done' "Dependencies… from the Timeline, the Browser, the view, the History list, with an Undo and a recompute ($1)"
}

run_layout floating
run_layout docked
ui_finish 'UI Dependencies of a design object'
