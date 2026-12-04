#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/commands/InspectCommands.cpp app/commands/SheetProcessCommands.cpp tools/cli
# The shared script of tools/ui-preselection-next-input-test.sh
# (mitcad#3168) on macOS.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-preselection-next-input-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/preselection-next-input.json" --save "$MITCAD_TEST_WORK/bodies.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/preselection-next-input.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app preselection-next-input --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/bodies.mitcad"
ui_expect_log '^TestDriver: done' 'the next click goes to the input after a selection made before the command'
ui_expect_no_log 'TestDriver: FAIL' 'no failed preselection assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt selection before a command'
