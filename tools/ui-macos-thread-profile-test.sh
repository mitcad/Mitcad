#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/thread.rs
# check-all sources: core/model-leaves/src/features/thread_table.rs core/model-api/src/threads.rs tools/cli
# check-all sources: tools/ui-scripts/thread-profile.mitcad-ui tools/ui-scripts/thread-profile.json
# Threads with diameters of their own in the Thread panel (mitcad#7288): the
# shared input script tools/ui-scripts/thread-profile.mitcad-ui of
# tools/ui-thread-profile-test.sh in the Qt frontend, in the Floating and
# the Docked layout, each on a design that mitcad-cli makes
# (tools/ui-scripts/thread-profile.json).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-thread-profile-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=140
for chrome in floating docked; do
  export MITCAD_TEST_WORK=$UI_OUT/files-$chrome
  mkdir -p "$MITCAD_TEST_WORK"
  "$cli" run "$here/ui-scripts/thread-profile.json" --save "$MITCAD_TEST_WORK/thread-profile.mitcad" || exit 1
  MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/thread-profile.mitcad-ui \
    ui_run_app "thread-profile-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" \
    --open "$MITCAD_TEST_WORK/thread-profile.mitcad"
  ui_expect_log '^TestDriver: done' "a thread's own diameters shown, kept, edited and opened again ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt thread-profile'
