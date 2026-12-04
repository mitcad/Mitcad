#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/thread/undercut.rs
# check-all sources: tools/cli tools/ui-scripts/thread-undercut.mitcad-ui
# The Undercut controls of Thread and of Hole's tapped threads
# (mitcad#3137, mitcad#3309): the shared input script
# tools/ui-scripts/thread-undercut.mitcad-ui of
# tools/ui-thread-undercut-test.sh in the Qt frontend, on the design that
# mitcad-cli makes (tools/ui-scripts/thread-undercut.json).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-thread-undercut-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/thread-undercut.json" --save "$MITCAD_TEST_WORK/thread-undercut.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/thread-undercut.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app thread-undercut --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/thread-undercut.mitcad"
ui_expect_log '^TestDriver: done' 'a typed undercut width stays when the size changes'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt thread-undercut'
