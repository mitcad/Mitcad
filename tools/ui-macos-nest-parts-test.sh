#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamNest.cpp app/cam/MainWindowCamNestView.cpp app/MainWindowJoints.cpp app/MainWindowMotion.cpp app/MainWindowExplode.cpp app/cam/NestPartsDialog.cpp app/OcctViewer.cpp core/model/src/document/cam/nest.rs core/model-api/src/cut_sheets/nest.rs core/model-drawing/src/nesting.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/nest-parts.mitcad-ui tools/ui-scripts/nest-parts.json
# Nest Parts (mitcad#3698): the shared input script tools/ui-scripts/nest-parts.mitcad-ui of
# tools/ui-nest-parts-test.sh in the Qt frontend. The Nest Parts dialog lays two boards out
# on a stock sheet with a setup for it; the copies are drawn in the view, and a face
# clicked on a copy selects its board's own face.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-nest-parts-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/nest-parts.json" --save "$MITCAD_TEST_WORK/nest-parts.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/nest-parts.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app nest-parts --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/nest-parts.mitcad"
ui_expect_log 'Nest Parts: 3 of 3 copies on 1 sheet' 'the parts were nested'
ui_expect_log 'Nest copies shown: Nest 1 S01 3' 'the copies were drawn'
ui_expect_log '^TestDriver: done' 'Nest Parts (mitcad#3698): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Nest Parts (mitcad#3698)'
