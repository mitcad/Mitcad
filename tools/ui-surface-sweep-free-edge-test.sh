#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/Command.cpp app/framework/Selection.cpp
# check-all sources: app/framework/OpeningEdges.cpp app/OcctViewer.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/features/path.rs
# check-all sources: core/model/src/features/geom_ref.rs core/model/src/features/sheet_edges.rs tools/cli
# check-all sources: tools/ui-scripts/surface-sweep-free-edge.mitcad-ui tools/ui-scripts/surface-sweep-free-edge.json
# Surface Sweep's Path takes a surface body's free edges (mitcad#2820,
# GitHub mitcad/Mitcad#882) through the real UI, the shared input script
# tools/ui-scripts/surface-sweep-free-edge.mitcad-ui (also run by
# tools/ui-windows-surface-sweep-free-edge-test.ps1 and
# tools/ui-macos-surface-sweep-free-edge-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/surface-sweep-free-edge.json: a box
# whose top face was unstitched and deleted, and a surface trimmed by a
# plane): the rim's free edge is offered and taken as the path, the sweep
# is added, edited from the timeline and rebuilt, and the trimmed
# surface's cut edge is a path too.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-sweep-free-edge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-surface-sweep-free-edge.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/surface-sweep-free-edge.mitcad-ui
"$cli" run "$here/ui-scripts/surface-sweep-free-edge.json" --save "$work/surface-sweep-free-edge.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/surface-sweep-free-edge.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Surface Sweep free edge driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Pick edge F1.b0/{"at":[20,5,5],"opening":{"faces":' 'the rim free edge offered as a path edge'
ui_expect_log 'Surface Sweep Path: 1 edge [edge {"at":[20,5,5]' 'a click takes the single free edge as the path'
ui_expect_log 'Editing F11 with Surface Sweep' 'the sweep along a free edge opens in its panel'
ui_expect_log 'Edited F11' 'the edited sweep rebuilds'
ui_expect_log 'Surface Sweep Path: 1 edge [edge {"at":[50,0,6]' 'the trimmed surface cut edge is a path too'
ui_expect_log 'TestDriver: done' 'every step passed'
ui_finish 'UI Surface Sweep along free edges of unstitched and trimmed surfaces'
