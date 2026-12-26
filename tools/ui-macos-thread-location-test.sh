#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/thread.rs
# check-all sources: tools/cli tools/ui-scripts/thread-location.mitcad-ui
# Thread Location on a thread over the whole face (mitcad#6672): the shared
# input script tools/ui-scripts/thread-location.mitcad-ui of
# tools/ui-thread-location-test.sh in the Qt frontend, on the design that
# mitcad-cli makes (tools/ui-scripts/thread-location.json).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-thread-location-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/thread-location.json" --save "$MITCAD_TEST_WORK/thread-location.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/thread-location.mitcad-ui \
  ui_run_app thread-location --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/thread-location.mitcad"
ui_expect_log '^TestDriver: done' 'Low End kept over the whole face'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt thread-location'
