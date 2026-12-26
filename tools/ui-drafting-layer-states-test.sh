#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/model-api/src/drafting_line.rs core/drafting/src/layers.rs
# check-all sources: core/drafting/src/layers core/drafting/src/command/layer_cmds.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-layer-states.mitcad-ui tools/ui-scripts/drafting-layer-states.json
# Layer merge, delete and layer states of 2D drafting (mitcad#5224) through
# the real UI, the shared input script
# tools/ui-scripts/drafting-layer-states.mitcad-ui (also run by
# tools/ui-windows-drafting-layer-states-test.ps1 and
# tools/ui-macos-drafting-layer-states-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-layer-states.json: Drawing1
# with the layers A, B, Walls and C and a line on each of A, B and C):
# Merge Layers… merges A and B into Walls, Delete Layer deletes the used
# layer C with its line moved to layer 0, a layer state saved on the
# command line gives Walls back on after it was turned off. First
# (mitcad#5311) Walls, whose handle is A while a layer is named A, is
# changed from the layer panel (On, Freeze, Lock, a rename, Make Current,
# Isolate, Color): each command names it by its name and changes Walls.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-layer-states-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-layer-states.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-layer-states.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-layer-states.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting layer states driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"cmd":"drafting_merge_layers"' 'Merge Layers merged A and B'
ui_expect_log '"cmd":"drafting_all_layers"' 'Unlock All unlocked every layer'
ui_expect_log '"entities":"move"' 'Delete Layer moved the used layer'"'"'s entity'
ui_expect_log 'TestDriver: model text layers.name=Walls.on = false' 'Walls turned off'
ui_expect_log 'TestDriver: model text layers.name=Walls.on = true' 'the layer state turned Walls on again'
ui_expect_log '"layer":"Walls","name":"Outer"' 'Walls renamed in place by its name (mitcad#5311)'
ui_expect_log 'TestDriver: done' 'layers merged, a used layer deleted, a layer state saved and restored'
ui_finish 'UI drafting layer states'
