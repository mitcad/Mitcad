#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/reference_geometry.rs core/model-commands/src/document/reference_links.rs
# check-all sources: core/model-api/src/reference_links.rs tools/cli
# check-all sources: tools/ui-scripts/reference-geometry.mitcad-ui tools/ui-scripts/reference-geometry.json
# Reference Geometry and Reference Edges (mitcad#3444, follow-up of
# mitcad#3200) through the real UI, in the Floating and the Docked layout:
# the shared input script tools/ui-scripts/reference-geometry.mitcad-ui
# (also run by tools/ui-windows-reference-geometry-test.ps1) on a design
# mitcad-cli makes (tools/ui-scripts/reference-geometry.json): two touching
# blocks in two components, the root active.
#   - Reference Edges: an edge of each block picked in its occurrence,
#     nothing activated; OK adds a linked curve.
#   - Reference Geometry: the two tops; OK adds one surface body of two
#     unsewn faces (8 edges), linked.
#   - The timeline's menu offers Detach from Source on a linked reference
#     and Link to Source on a detached one, never both; each is one undo
#     step that undo and redo restore; detached, the body keeps its shape
#     while its source changes, linked again it follows.
#   - The edit panel of a detached reference has its picks; OK links it.
#   - A detached reference whose source was deleted: Link to Source is
#     refused, the message band saying what to select again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-reference-geometry-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design stays in the git-ignored build folder.
work=$root/build/ui-reference-geometry${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/reference-geometry.mitcad-ui
"$cli" run "$here/ui-scripts/reference-geometry.json" --save "$work/reference-geometry.mitcad" || exit 1
ui_start_display

# references layout [app arguments]: the script's steps in one layout, on a
# fresh copy of the design.
references() {
  echo "=== Reference Geometry and Reference Edges, $1"
  shift
  cp "$work/reference-geometry.mitcad" "$work/layout.mitcad" || { ui_fail 'the design could not be copied'; return; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/layout.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Reference Geometry driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Reference|Source|Message band' "$UI_LOG" | tail -40 >&2; ui_fail 'Reference Geometry driver failed'; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Reference Edges Edges: 2 edges' 'Reference Edges takes an edge of each component'
  ui_expect_log 'Added Reference Edges' 'OK adds the linked curve'
  ui_expect_log 'Reference Geometry Geometry: 2 faces' 'Reference Geometry takes a face of each component'
  ui_expect_log 'Added Reference Geometry' 'OK adds the linked surface body'
  ui_expect_log 'Detach from Source of ReferenceFaces1: done' 'the timeline detaches the reference'
  ui_expect_log 'Link to Source of ReferenceFaces1: done' 'the timeline links it again'
  ui_expect_log 'Undo: Link ReferenceFaces1' 'undo takes the link back'
  ui_expect_log 'Link to Source of ReferenceEdges1: done' 'the same on the edges'
  ui_expect_log 'Editing F4 with Reference Geometry' 'the edit panel of a detached reference'
  ui_expect_log 'Link to Source of ReferenceFaces1 refused: ' 'a link to a deleted source is refused'
  ui_expect_log 'TestDriver: done' 'Reference Geometry and Reference Edges'
}

references "Floating" --chrome=floating
if ui_layout_part docked; then
  references "Docked" --chrome=docked
fi
ui_finish 'UI Reference Geometry and Reference Edges'
