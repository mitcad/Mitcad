#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/PickListView.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/browser/BrowserPanel.cpp app/commands/MoveCommands.cpp
# check-all sources: core/model/src/document/selectable.rs tools/cli
# check-all sources: tools/ui-scripts/viewport-selectable.mitcad-ui tools/ui-scripts/viewport-selectable.json
# Selectable (mitcad#3292, GitHub mitcad/Mitcad#1059) through the real UI,
# on a design that mitcad-cli makes (tools/ui-scripts/viewport-selectable.json:
# a large plate over a small block in the root, seen from the top, and a
# component placed twice beside them), with the input script
# tools/ui-scripts/viewport-selectable.mitcad-ui: the plate made unselectable
# from the view's context menu stays drawn, and the view's picks pass it by
# (its pick places, a click, the overlap list, a crossing window, and a
# window inside Align decided by the bodies' boxes) to the block behind
# it; one occurrence made unselectable from its Browser row leaves the other
# picked; the Browser still selects both rows and picks them again from
# their menus; undo keeps the plate out again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-viewport-selectable-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design in build/ui-viewport-selectable/ (overwritten by the next run).
work=$root/build/ui-viewport-selectable
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/viewport-selectable.mitcad-ui
"$cli" run "$here/ui-scripts/viewport-selectable.json" --save "$work/selectable.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/selectable.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "viewport selectable driver timed out"; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -30 >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Unselectable: Body1' 'the plate kept out of picking from the view'"'"'s menu'
ui_expect_log 'Selected: 1 face [face ' 'a click through the plate selects the block'"'"'s face'
ui_expect_log 'Window pick by bounds: ' 'Align'"'"'s window decided by the bodies'"'"' boxes'
ui_expect_log 'Selectable Root/Part:1: off' 'Part:1 kept out from its Browser row'
ui_expect_log 'Selectable Root/Part:1: on' 'Part:1 picked again from its Browser row'
ui_expect_log 'Selectable Root/Bodies/Body1: on' 'the plate picked again from its Browser row'
ui_expect_log 'TestDriver: done' 'the script ran to its end'
ui_finish 'UI viewport selectable'
