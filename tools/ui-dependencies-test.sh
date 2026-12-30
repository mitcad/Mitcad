#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependenciesDialog.hpp
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineWidget.cpp
# check-all sources: core/model-commands/src/document/dependencies.rs core/model-api/src/dependencies.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: app/MainWindowUsedGeometry.cpp app/framework/BodyParts.cpp app/view/FramedCorners.hpp
# check-all sources: app/view/ViewReveal.cpp core/model-commands/src/document/dependency_geometry.rs
# check-all sources: tools/ui-scripts/dependencies.mitcad-ui tools/ui-scripts/dependencies.json
# check-all sources: tools/ui-scripts/dependencies-assembly.json
# Dependencies… (mitcad#5752, GitHub mitcad/Mitcad#1809; mitcad#5799)
# through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/dependencies.json): from Extrude1's Timeline cell, from
# Body1's Browser row and from the view's menu on a face of Body1, the
# window lists Sketch1 above Extrude1 and Fillet1 below it, highlights the
# chosen row and ends the highlight when it closes; Find in Timeline finds
# the feature. An Undo and a recompute while the window is open leave no
# row and no highlight of an object that is gone. The view is zoomed,
# panned and turned beside the open window, Fit and F6 frame the chosen
# row's object, a component far off the screen too, and Edit opens the
# editor once the window has closed (mitcad#6964). The same from the
# History list's row. A row whose dependency names geometry highlights only
# that and the view frames it (mitcad#7005): a fillet's edge, and in a
# second design (tools/ui-scripts/dependencies-assembly.json) a
# constraint's faces and a sketch's face, where their components are
# placed. The steps are
# tools/ui-scripts/dependencies.mitcad-ui, run in the Floating layout. The
# same in the Docked layout is tools/ui-dependencies-docked-test.sh's, twice
# a day (mitcad#7280).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-dependencies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The layout this run checks: Floating, the default one. The Docked pass is
# a test of its own, tools/ui-dependencies-docked-test.sh, which runs this
# script with docked, twice a day (mitcad#7280).
UI_LAYOUT_PASS=${UI_LAYOUT_PASS:-floating}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-dependencies.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_LOG_ORIENTATION_CUBE=1 # the cube's places, for the clicks on it
export MITCAD_TEST_INPUT=$here/ui-scripts/dependencies.mitcad-ui
# No multisampling (mitcad#7280, as ui-flex's and ui-build's): the test reads
# logged places and states, never the view's pixels. Most of its slow steps
# were frames of the whole scene, 0.3 to 3 s each on a loaded machine, and
# four samples on the software renderer make each one dearer. The samples are
# drawn by the UI tests that read pixels.
export MITCAD_VIEWPORT_AA=off
"$cli" run "$here/ui-scripts/dependencies.json" --save "$work/dependencies.mitcad" || exit 1
"$cli" run "$here/ui-scripts/dependencies-assembly.json" --save "$work/dependencies-assembly.mitcad" || exit 1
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
  ui_expect_log 'Dependencies fit Fillet1' "Fit on the chosen row ($1)"
  ui_expect_log 'Dependencies fit Far:1' "Fit on a component off the screen ($1)"
  ui_expect_log 'Timeline presentation: history list' "the History list's row ($1)"
  ui_expect_log 'Dependencies highlight Base2 in Cross: 1 faces, 0 edges' "a constraint's input row highlights its face ($1)"
  ui_expect_log 'TestDriver: done' "Dependencies… from the Timeline, the Browser, the view, the History list, with an Undo and a recompute, the view navigated and fitted beside the window ($1)"
}

run_layout "$UI_LAYOUT_PASS"
ui_finish 'UI Dependencies of a design object'
