#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/drafting/src/layers.rs core/drafting/src/properties.rs
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing tools/ui-scripts/drafting-layers.mitcad-ui tools/ui-scripts/drafting-layers.json
# check-all sources: app/MainWindow.cpp app/framework/MessageLog.cpp app/browser/DocumentHost.hpp
# The 2D drafting layers and the Properties palette (mitcad#4743): the
# shared input script tools/ui-scripts/drafting-layers.mitcad-ui of
# tools/ui-drafting-layers-test.sh in the Qt frontend: New Layer, VP Freeze
# in one viewport only, and the Properties palette's Layer and Line Type.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-layers-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-layers.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-layers.mitcad-ui \
  ui_run_app drafting-layers --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"cmd":"drafting_add_layer"' 'New Layer added a layer'
ui_expect_log '^TestDriver: model text layers[.]name=Layer1[.]viewport_frozen = true$' 'VP Freeze froze Layer1 in view 1'
ui_expect_log '^TestDriver: model text layers[.]name=Layer1[.]viewport_frozen = false$' 'Layer1 stayed thawed in view 2'
ui_expect_log '"linetype":"DASHED"' 'the Properties palette changed the line type'
ui_expect_log '^TestDriver: done' 'a layer made, frozen in one viewport, a selection moved to it and dashed'
ui_expect_no_log 'TestDriver: FAIL' 'no failed layers assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting layers'
