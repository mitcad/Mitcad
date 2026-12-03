#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.hpp app/framework/Command.cpp
# check-all sources: app/framework/Selection.cpp app/framework/OpeningEdges.cpp app/OcctViewer.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/features/geom_ref.rs core/model/src/features/revolve.rs core/model/src/features/helix.rs
# check-all sources: core/model/src/features/sheet_edges.rs
# check-all sources: tools/ui-scripts/surface-revolve-free-edge.mitcad-ui tools/ui-scripts/surface-revolve-free-edge.json
# check-all sources: tools/ui-scripts/surface-revolve-free-edge-reopen.mitcad-ui tools/ui-scripts/surface-revolve-free-edge-check.json
# Surface Revolve's and Surface Helix's Axis take a straight free edge of a
# surface body (mitcad#2889, a follow-up of mitcad#2820) through the real
# UI, the shared input scripts
# tools/ui-scripts/surface-revolve-free-edge.mitcad-ui and
# surface-revolve-free-edge-reopen.mitcad-ui (also run by
# tools/ui-windows-surface-revolve-free-edge-test.ps1 and
# tools/ui-macos-surface-revolve-free-edge-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/surface-revolve-free-edge.json: a box
# whose top face was unstitched and deleted, and a sketch beside its rim):
#   - the rim's straight free edge is offered and taken as the axis of a
#     surface revolve and of a surface helix, both added; the design is
#     saved with the edge as their axis (`openings`);
#   - opened again, both rebuild, open from the timeline in their panels
#     and rebuild after a change; saved again, the edits are kept.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-revolve-free-edge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-surface-revolve-free-edge.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/surface-revolve-free-edge.mitcad
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/surface-revolve-free-edge.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display

# run_phase <script>: one of the shared scripts on the design.
run_phase() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the shared steps"
}

# check_design <jq filter> <expected> <what>: the saved design's features.
check_design() {
  local actual
  actual=$(jq -c "$1" "$design") || ui_fail "cannot read $design"
  [ "$actual" = "$2" ] || ui_fail "$3: $actual"
  echo "ok   $3"
}

run_phase surface-revolve-free-edge
ui_expect_log 'Pick edge F1.b0/{"at":[10,0,5],"opening":{"faces":' 'the rim free edge offered as an axis'
ui_expect_log 'Surface Revolve Axis: 1 edge [edge {"at":[10,0,5]' 'a click takes the single free edge as the revolve axis'
ui_expect_log 'Surface Helix Axis: 1 edge [edge {"at":[10,0,5]' 'a click takes the single free edge as the helix axis'
# (Compared in jq: the file writes the point as 10.0, 0.0, 5.0.)
on_rim='(.axis.openings[0].at[0] == [10, 0, 5])'
axes="[.features[] | select(.type == \"revolve\" or .type == \"helix\") | [.type, .axis.body, $on_rim, (.axis | has(\"edges\"))]]"
check_design "$axes" '[["revolve","F1.b0",true,false],["helix","F1.b0",true,false]]' \
  'saved with the free edge as the axis of both'
"$cli" run "$here/ui-scripts/surface-revolve-free-edge-check.json" --open "$design" > "$work/check.log" 2>&1 || {
  cat "$work/check.log"
  ui_fail 'the saved design does not rebuild'
}
echo "ok   the saved design rebuilds"

run_phase surface-revolve-free-edge-reopen
ui_expect_log 'Editing F6 with Surface Revolve' 'the reopened revolve opens in its panel'
ui_expect_log 'Edited F6' 'the edited revolve rebuilds'
ui_expect_log 'Editing F7 with Surface Helix' 'the reopened helix opens in its panel'
ui_expect_log 'Edited F7' 'the edited helix rebuilds'
edits="[.features[] | select(.type == \"revolve\" or .type == \"helix\") | [.extent.type // .left_handed, $on_rim]]"
check_design "$edits" '[["angle",true],[true,true]]' 'saved again with the edits, the axis kept'
"$cli" run "$here/ui-scripts/surface-revolve-free-edge-check.json" --open "$design" > "$work/check.log" 2>&1 || {
  cat "$work/check.log"
  ui_fail 'the edited design does not rebuild'
}
ui_finish 'UI Surface Revolve and Surface Helix about a free edge, saved, opened again and edited'
