#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/drafting/src/properties core/drafting/src/properties.rs core/drafting/src/layers.rs
# check-all sources: tools/ui-scripts/drafting-properties-model.mitcad-ui tools/ui-scripts/drafting-properties-model.json tools/ui-scripts/drafting-dynamic-door.dxf
# The Properties of the Model tab's selection (mitcad#5217): the shared
# input script tools/ui-scripts/drafting-properties-model.mitcad-ui of
# tools/ui-drafting-properties-model-test.sh in the Qt frontend: a circle's
# Radius, a hatch's Scale and a block reference's attribute value typed, a
# mixed selection's Layer and the door's Visibility State chosen in the
# drawing panel.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-properties-model-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-properties-model.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
cp "$here/ui-scripts/drafting-dynamic-door.dxf" "$MITCAD_TEST_WORK/door.dxf" || exit 1
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/door.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-properties-model.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-properties-model --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"radius":"8"' "the circle's radius typed"
ui_expect_log '"pattern_scale":"2"' "the hatch's scale typed"
ui_expect_log '"attribute:NUMBER":"D9"' "the attribute's value typed"
ui_expect_log '"layer":"Walls"' 'the mixed selection moved to Walls'
ui_expect_log '"dynamic:Visibility State":"Closed"' 'the door shown closed'
ui_expect_log '^TestDriver: done' 'every step passed'
ui_expect_no_log 'TestDriver: FAIL' 'no failed properties assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting properties of the model space'
