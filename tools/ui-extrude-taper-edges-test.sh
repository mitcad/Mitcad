#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp core/model/src/features/extrude/taper_edges.rs
# check-all sources: geometry/src/wall_taper.cpp geometry/src/extrude.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-taper-edges.mitcad-ui tools/ui-scripts/extrude-taper-edges.json
# check-all sources: core/model/src/features/extrude/thin_source.rs app/framework/TestDriverPicks.cpp
# Extrude's Taper Edges (mitcad#3910, GitHub mitcad/Mitcad#1349) through
# the real UI, in the Floating and the Docked layout: the input script
# tools/ui-scripts/extrude-taper-edges.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/extrude-taper-edges.json). A stored
# extrusion whose Taper Angle leans one edge's wall loads with Taper
# Edges: Selected Edges beside the Taper Angle, previews and saves the
# same solid; set to All Edges it leans every wall. Then (mitcad#4001) the
# edge to lean is clicked in the view: on a block's top face extruded as
# a solid, and on another block's top face as Thin Extrude walls.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-taper-edges-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-taper-edges.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-taper-edges.mitcad-ui
"$cli" run "$here/ui-scripts/extrude-taper-edges.json" --save "$work/extrude-taper-edges.mitcad" || exit 1
ui_start_display

# taper_edges layout [app arguments]: the script's steps in one layout, on
# a fresh copy of the design.
taper_edges() {
  echo "=== Taper Edges, $1"
  shift
  cp "$work/extrude-taper-edges.mitcad" "$work/layout.mitcad" || {
    ui_fail 'the design could not be copied'
    return
  }
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/layout.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Taper Edges driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Edited F2' 'the edited extrusion is saved'
  ui_expect_log 'TestDriver: done' 'Taper Edges loads, previews and saves its picks'
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  taper_edges "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  taper_edges "Docked" --chrome=docked
fi
ui_finish 'UI Extrude Taper Edges'
