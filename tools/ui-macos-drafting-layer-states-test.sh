#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/model-api/src/drafting_line.rs core/drafting/src/layers.rs
# check-all sources: core/drafting/src/layers core/drafting/src/command/layer_cmds.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-layer-states.mitcad-ui tools/ui-scripts/drafting-layer-states.json
# Layer merge, delete and layer states of 2D drafting (mitcad#5224): the
# shared input script tools/ui-scripts/drafting-layer-states.mitcad-ui of
# tools/ui-drafting-layer-states-test.sh in the Qt frontend: Merge
# Layers…, Delete Layer with its entities moved, a layer state saved and
# restored on the command line; first (mitcad#5311) Walls, whose handle
# is A while a layer is named A, changed from the layer panel by its name.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-layer-states-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-layer-states.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-layer-states.mitcad-ui \
  ui_run_app drafting-layer-states --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"cmd":"drafting_merge_layers"' 'Merge Layers merged A and B'
ui_expect_log '"cmd":"drafting_all_layers"' 'Unlock All unlocked every layer'
ui_expect_log '"entities":"move"' 'Delete Layer moved the used layer'"'"'s entity'
ui_expect_log '^TestDriver: model text layers[.]name=Walls[.]on = false$' 'Walls turned off'
ui_expect_log '^TestDriver: model text layers[.]name=Walls[.]on = true$' 'the layer state turned Walls on again'
ui_expect_log '^TestDriver: done' 'layers merged, a used layer deleted, a layer state saved and restored'
ui_expect_no_log 'TestDriver: FAIL' 'no failed layer states assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting layer states'
