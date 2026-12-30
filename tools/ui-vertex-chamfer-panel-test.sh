#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/chamfer.rs core/ffi-kernel/src/kernel/vertex_chamfer.rs geometry/src/vertex_chamfer.cpp
# check-all sources: app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/vertex-chamfer-panel.mitcad-ui tools/ui-scripts/vertex-chamfer-panel.json tools/cli
# Chamfer's Type Vertex in the panel (mitcad#4022, after mitcad#3943)
# through the real UI, in the Floating and the Docked layout: the shared
# input script tools/ui-scripts/vertex-chamfer-panel.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/vertex-chamfer-panel.json): a 40 x 30 x 20
# box. Type Vertex shows Vertices; a corner with Equal Distance and a corner
# with Three Distances (D1, D2 and D3 along its edges by name) are added from
# the panel, each reopened for an edit that loads its values and changes one,
# and save and reopen keep them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-vertex-chamfer-panel-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-vertex-chamfer-panel.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/vertex-chamfer-panel.mitcad-ui
"$cli" run "$here/ui-scripts/vertex-chamfer-panel.json" --save "$work/made.mitcad" || exit 1
ui_start_display

# corners layout [app arguments]: the script's steps in one layout, on a
# fresh copy of the design (the script saves and opens it again by name).
corners() {
  echo "=== Chamfer Type Vertex, $1"
  shift
  cp "$work/made.mitcad" "$work/vertex-chamfer-panel.mitcad" || { ui_fail 'the design could not be copied'; return; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/vertex-chamfer-panel.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Chamfer Type Vertex driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Panel Chamfer input vertices.0.distance at' 'Type Vertex shows the Vertices list'
  ui_expect_log 'Added vertex chamfer on 1 vertex' 'OK adds a vertex chamfer'
  ui_expect_log 'Editing F3 with Chamfer' 'the Three Distances chamfer reopens for an edit'
  ui_expect_log 'Edited F2' 'the Equal Distance chamfer is edited'
  ui_expect_log 'TestDriver: done' 'both corners added, edited, saved and reopened'
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  corners "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  corners "Docked" --chrome=docked
fi
ui_finish 'UI chamfer type vertex'
