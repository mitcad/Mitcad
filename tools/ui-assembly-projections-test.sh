#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/files/MainWindowEditInPlace.cpp app/MainWindow.cpp
# check-all sources: app/MainWindowContextMenu.cpp app/sketch/SketchController.cpp app/sketch/SketchModel.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverCommands.cpp
# check-all sources: app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/model-commands/src/document/assembly_projections.rs core/model/src/document/assembly_projection_cycles.rs
# check-all sources: core/model/src/document/edit_in_place.rs core/model-api/src/sketch.rs
# check-all sources: core/model-api/src/edit_in_place.rs core/sketch/src/assembly_projection.rs tools/cli
# check-all sources: tools/ui-scripts/assembly-projections.mitcad-ui tools/ui-scripts/edit-in-place-part.json
# check-all sources: tools/ui-scripts/edit-in-place-holder.json
# Assembly projections in the UI (mitcad#3557, follow-up of mitcad#3496):
# the input script tools/ui-scripts/assembly-projections.mitcad-ui on the
# Edit in Place fixtures that mitcad-cli makes, in the Floating and the
# Docked layout. A part edited in place projects the plate of its assembly:
# Project's Link to Assembly is hidden until a pick of the assembly and,
# checked, keeps the projection linked to the assembly's file; Freeze
# Projection is in the SKETCH tab's MODIFY menu and, with Update Assembly
# Projections, in the projected line's context menu; Update Assembly
# Projections runs from the command search; Freeze Projection unlinks the
# line and Undo links it again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-assembly-projections-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-assembly-projections.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/assembly-projections.mitcad-ui
ui_start_display

# projections NAME [app arguments]: the script's steps in one layout, on
# new copies of the fixtures in a folder of their own.
projections() {
  local name=$1
  shift
  echo "=== Assembly projections, $name"
  local files=$WORK/$name
  mkdir -p "$files"
  "$CLI" run "$here/ui-scripts/edit-in-place-part.json" --save "$files/part.mitcad" || exit 1
  # The holder made in the part's folder: the link is part.mitcad.
  (cd "$files" && "$CLI" run "$here/ui-scripts/edit-in-place-holder.json" --save "$files/holder.mitcad") || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/holder.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the assembly projections driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Project with Options…: Link to Assembly = on' "$name: Link to Assembly shown for the assembly's face and checked"
  ui_expect_log 'Update Assembly Projections from holder.mitcad: 0 sketches updated' \
    "$name: Update Assembly Projections from the command search"
  ui_expect_log 'Froze projected geometry: ' "$name: Freeze Projection from the context menu"
  ui_expect_log 'TestDriver: quit' "$name: the menus, the update, Freeze Projection and Undo ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  projections "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  projections "Docked" --chrome=docked
fi
ui_finish 'UI Assembly projections'
