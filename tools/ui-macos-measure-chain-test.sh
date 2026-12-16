#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/CommandSession.cpp app/OcctViewer.cpp tools/cli
# Measure's reset by a click on empty space and its chain by Cmd + click
# (mitcad#5069): the shared tools/ui-scripts/measure-chain.mitcad-ui in the
# shared Qt UI, as tools/ui-measure-chain-test.sh runs it on Linux (the
# script's ctrl is Qt's Control modifier, the Cmd key on macOS).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-measure-chain-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=230
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/measure-edge-total.json" --save "$MITCAD_TEST_WORK/chain.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/measure-chain.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app measure-chain --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/chain.mitcad"
ui_expect_log '^Measure: a click on empty space clears Selection 1, Selection 2$' 'a click on empty space clears both picks'
ui_expect_log '^TestDriver: done' 'Cmd + click chains the measurements, empty space clears them'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Measure assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Measure chain and reset'
