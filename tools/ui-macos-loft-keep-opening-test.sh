#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: geometry/src/loft.cpp geometry/src/loft_skin.cpp core/model/src/features/loft.rs tools/cli
# check-all sources: tools/ui-scripts/loft-keep-opening.mitcad-ui tools/ui-scripts/loft-keep-opening.json
# The Loft panel's Keep Opening (mitcad#5928): the shared input script
# tools/ui-scripts/loft-keep-opening.mitcad-ui of
# tools/ui-loft-keep-opening-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-loft-keep-opening-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/loft-keep-opening.json" --save "$MITCAD_TEST_WORK/loft.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/loft-keep-opening.mitcad-ui \
  ui_run_app loft-keep-opening --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/loft.mitcad"
ui_expect_log '^Edited F6' 'the loft between the two faces is edited with Keep Opening'
ui_expect_log '^TestDriver: done' 'hollow with Keep Opening, kept when opened again, filled again when cleared'
ui_expect_no_log 'TestDriver: FAIL' 'no failed loft keep opening assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Loft panel Keep Opening, offered for two faces, kept through edits, cleared to fill again'
