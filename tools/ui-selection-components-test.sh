#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSelectionCreate.cpp app/framework/SelectionCreate.cpp
# check-all sources: app/framework/SelectionCreate.hpp app/framework/WindowStyle.cpp app/MainWindow.cpp
# check-all sources: app/framework/PlaceWatcher.hpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp
# check-all sources: app/browser/BrowserMaterialMenu.cpp app/commands/MoveCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/selection-components.mitcad-ui tools/ui-scripts/selection-components.json
# The selection card's Component row and Paste of several copied
# components (mitcad#4355, GitHub mitcad/Mitcad#1419) through the real UI,
# the input script tools/ui-scripts/selection-components.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/selection-components.json:
# Base:1 and Lid:1 in the root), in the Floating and the Docked layout:
# two components selected in the Browser show the Component row with its
# five buttons, every label whole at the card's width (mitcad#5574: the
# tiles wrap onto a second row) and its place logged again once the area
# and the volume have made the card higher (mitcad#7271), each of which
# runs its command for both (Ground and Unground, Selectable off and on,
# Material ▸ of their bodies, Move/Copy with both); Copy of both and Paste on the root's row make two new
# occurrences of their components, placed by Move/Copy, in one undo step;
# Paste New makes two new components in one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-components-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selection-components.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/selection-components.mitcad-ui
ui_start_display

# selection_components NAME [app arguments]: the script's steps in one
# layout, on a new copy of the design in a folder of its own.
selection_components() {
  local name=$1
  shift
  echo "=== The Component row and Paste of several components, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/selection-components.json" --save "$files/selection-components.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/selection-components.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the selection components driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Selection card component: Copy | Move/Copy | Material | Ground | Selectable (checked)' \
    "$name: two components selected show the Component row's five buttons"
  # The tiles' labels whole at the card's width (mitcad#5574).
  ui_expect_log 'Selection card component labels: whole' "$name: every tile's label whole"
  if grep -q '^Selection card component labels: cut' "$UI_LOG"; then
    ui_fail "$name: a tile's label is cut: $(grep '^Selection card component labels: cut' "$UI_LOG" | tail -1)"
    exit 1
  fi
  ui_expect_log 'Ground Base:1, Lid:1' "$name: Ground grounds both"
  ui_expect_log 'Unselectable: Base:1, Lid:1' "$name: Selectable turns both off"
  ui_expect_log 'Material for 2 components: bodies F2.b0, F4.b0' "$name: Material for both components' bodies"
  ui_expect_log 'Move/Copy Objects: 2 components' "$name: Move/Copy with both"
  ui_expect_log 'Pasted 2 components as one step' "$name: Paste and Paste New of both, one undo step each"
  ui_expect_log 'TestDriver: quit' "$name: every step ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  selection_components "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  selection_components "Docked" --chrome=docked
fi
ui_finish 'UI Component row and Paste of several components'
