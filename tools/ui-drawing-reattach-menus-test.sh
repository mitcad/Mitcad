#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-reattach-menus.mitcad-ui tools/ui-scripts/drawing-dimension-picks.json
# Re-attach's right-click menus and its picks kept marked (mitcad#6962,
# GitHub mitcad/Mitcad#1964) through the real UI, the input script
# tools/ui-scripts/drawing-reattach-menus.mitcad-ui on the plate of
# tools/ui-scripts/drawing-dimension-picks.json: Perpendicular to Edge
# chosen after the first pick keeps it and writes both picks and the edge
# in one step; Tangent Near and Tangent Far against a pick clicked and one
# kept, offered before there is one; Cancel and a right click elsewhere
# cancel; every pick made stays marked until Re-attach ends.
# In both layouts: the Type is shown in the layout's own panel, and its
# rebuild gives the keyboard back to the sheet (Enter after the menu).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-reattach-menus-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-reattach-menus.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-reattach-menus.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-dimension-picks.json" --save "$work/made.mitcad" || exit 1
ui_start_display

# menus NAME [app arguments]: the script's steps in one layout, on a copy
# of the design in a folder of its own.
menus() {
  local name=$1
  shift
  echo "=== Re-attach's right-click menus, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  cp "$work/made.mitcad" "$files/plate.mitcad" || { ui_fail "$name: no copy of the design"; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/plate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the re-attach menus driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing Re-attach tool menu chose perpendicular_to_edge' "$name: the direction chosen by a right click"
  ui_expect_log 'Drawing Re-attach tool menu chose far: Tangent far point of ' "$name: the far tangent point"
  ui_expect_log 'Drawing Re-attach marks: made 1, 2, 3, asked none' "$name: every pick made stays marked"
  ui_expect_log 'TestDriver: done' "$name: Re-attach by its right-click menus"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  menus Floating --chrome=floating
fi
if ui_layout_part docked; then
  menus Docked --chrome=docked
fi
ui_finish 'UI drawing re-attach menus'
