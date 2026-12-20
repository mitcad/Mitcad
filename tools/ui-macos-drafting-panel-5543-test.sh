#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp app/icons tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/model-api/src/drafting_line.rs core/drafting/src/variables.rs core/drafting/src/command/select_cmds.rs core/drafting/src/space.rs
# check-all sources: tools/ui-scripts/drafting-panel-5543.mitcad-ui tools/ui-scripts/drafting-panel-5543.json
# The drawing panel without a sideways scroll bar (mitcad#5543): the
# shared input script tools/ui-scripts/drafting-panel-5543.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-panel-5543.json:
# 40 layers of long names, three lines and a circle): at the panel's 280
# and 230 px no list shows a sideways scroll bar; the current-layer
# choice, the New Entities rows (Color, Line Weight, Text Height), the
# Properties header's type filter, Quick Select and Select Objects.
# The shared steps of tools/ui-drafting-panel-5543-test.sh in the Qt
# frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-panel-5543-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-panel-5543.json" --save "$MITCAD_TEST_WORK/panel.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-panel-5543.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-panel-5543 --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/panel.mitcad"
ui_expect_log 'Drawing panel draftLayerList sideways scroll bar none' 'the layer list without a sideways scroll bar'
ui_expect_log 'Drawing panel width 230 remembered' 'the panel at its least width'
ui_expect_log '"cmd":"drafting_set_variables"' 'a New Entities row set'
ui_expect_log '"how":"filter"' 'the type filter narrowed the selection'
ui_expect_log '^TestDriver: done' 'the panel without a sideways scroll bar, its new controls working'
ui_expect_no_log 'TestDriver: FAIL' 'no failed drafting panel assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting panel without a sideways scroll bar'
