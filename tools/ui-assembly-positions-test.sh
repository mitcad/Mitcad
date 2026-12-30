#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/commands/JointCommands.cpp app/commands/SketchCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/MainWindow.cpp app/sketch/SketchController.cpp app/sketch/SketchModel.cpp
# check-all sources: core/model/src/document/assembly_positions.rs core/model/src/assembly_positions.rs
# check-all sources: core/model/src/recompute/positions.rs core/model-api/src/assembly_positions.rs tools/cli
# check-all sources: tools/ui-scripts/assembly-positions.mitcad-ui tools/ui-scripts/assembly-positions.json
# Saved Positions of an assembly in the UI (mitcad#3705, follow-up of
# mitcad#3395): the input script tools/ui-scripts/assembly-positions.mitcad-ui
# on the design tools/ui-scripts/assembly-positions.json makes, in the
# Floating and the Docked layout. The Browser's Positions folder lists the
# saved Positions: a row renamed and deleted from its menu (Undo brings it
# back), shown by a double-click, and Capture Position from the folder's
# menu; Projection Position picks again the Position a projected line is
# seen in (the MODIFY menu and the line's context menu); Project's Position
# chooser shows for a pick of another component's face and makes the
# projection in the Position chosen; Show Position's panel drives the design
# to a Position.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-assembly-positions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-assembly-positions.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/assembly-positions.mitcad-ui
ui_start_display

# positions NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
positions() {
  local name=$1
  shift
  echo "=== Assembly positions, $name"
  local files=$WORK/$name
  mkdir -p "$files"
  "$CLI" run "$here/ui-scripts/assembly-positions.json" --save "$files/positions.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/positions.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the assembly positions driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Renamed High to Top' "$name: a Position renamed from its row's menu"
  ui_expect_log 'Projection position: 1 projection(s) seen in position Top' \
    "$name: Projection Position from the line's context menu"
  ui_expect_log 'Projected 1 item(s)' "$name: Project in a Position"
  ui_expect_log 'Showed position Low' "$name: a Position shown by a double-click on its row"
  ui_expect_log 'Showed position Top' "$name: Show Position's panel"
  ui_expect_log 'Deleted position Top' "$name: a Position deleted from its row's menu"
  ui_expect_log 'Captured position Middle' "$name: Capture Position from the folder's menu"
  ui_expect_log 'TestDriver: quit' "$name: the folder, the panels and the menus ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  positions "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  positions "Docked" --chrome=docked
fi
ui_finish 'UI Assembly positions'
