#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/features core/model-leaves/src/features core/model-api/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-flange-sizes.mitcad-ui tools/ui-scripts/sheet-flange-sizes.json
# Flange's sizes as dimensions in the view (mitcad#3717) in the Qt frontend
# on macOS, as tools/ui-sheet-flange-sizes-test.sh on Linux: the shared
# steps tools/ui-scripts/sheet-flange-sizes.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sheet-flange-sizes.json): the flange
# edited shows its six sizes with their values where each is measured, and
# the dimensions follow the panel's changed Relief Depth and Length.
# Usage: bash tools/ui-macos-sheet-flange-sizes-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sheet-flange-sizes-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sheet-flange-sizes.json" --save "$MITCAD_TEST_WORK/sheet-flange-sizes.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/sheet-flange-sizes.mitcad-ui \
  ui_run_app sheet-flange-sizes --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/sheet-flange-sizes.mitcad"
ui_expect_log '^Editing F4 with Flange$' 'the flange opened in Flange'
ui_expect_log '^TestDriver: done' 'the six sizes shown where measured, following the panel'"'"'s values'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Flange'"'"'s six sizes as dimensions in the view'
