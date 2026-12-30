#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/commands/ChamferHandles.cpp app/framework/Command.hpp
# check-all sources: app/MainWindowFlexEdit.cpp app/MainWindow.hpp app/OcctViewer.hpp app/framework/ManipulatorOverlay.cpp
# check-all sources: tools/ui-scripts/fillet-handle-double-click.mitcad-ui tools/ui-scripts/fillet-handle-double-click.json tools/cli
# Fillet's and Chamfer's handles in an edit opened by a double-click in the
# view stand on the set's edge nearest the click (mitcad#4637, GitHub
# mitcad/Mitcad#1521) through the real UI, the shared input script
# tools/ui-scripts/fillet-handle-double-click.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/fillet-handle-double-click.json): a box
# with its four vertical edges rounded in one set and a second box with two
# of them bevelled in one set. Opened from the timeline, each handle stands
# on its set's first edge, as before; opened by a double-click on the
# rounding or the bevel of another edge of the set, on that edge, and a drag
# of it changes the set's value. In the Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-handle-double-click-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-fillet-handle-double-click.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-handle-double-click.mitcad-ui
ui_start_display

nearest_handle() {
  local name=$1
  shift
  echo "=== Handles on the edge nearest the double-click, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/fillet-handle-double-click.json" --save "$files/handles.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/handles.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the handle driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Double-click on an item of F3 opens Edit Fillet1' "$name: the rounding's double-click opened Fillet1"
  ui_expect_log 'Edited F3' "$name: the dragged Radius kept"
  ui_expect_log 'Double-click on an item of F6 opens Edit Chamfer1' "$name: the bevel's double-click opened Chamfer1"
  ui_expect_log 'Edited F6' "$name: the dragged Distance kept"
  ui_expect_log 'TestDriver: done' "$name: each handle on the edge nearest the double-click, the first edge from the timeline"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  nearest_handle "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  nearest_handle "Docked" --chrome=docked
fi
ui_finish 'UI Fillet and Chamfer handles nearest the double-click'
