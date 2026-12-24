#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FlattenCommands.cpp app/framework/Command.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/flatten.mitcad-ui tools/ui-scripts/flatten-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/flatten.json tools/ui-scripts/flatten-check.json
# Flatten (mitcad#6260, Surface > Modify): the shared input scripts of
# tools/ui-flatten-test.sh in the Qt frontend (flatten.mitcad-ui, then
# flatten-reopen.mitcad-ui on the saved design), each saved design checked
# with flatten-check.json.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-flatten-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/flatten.mitcad
"$cli" run "$here/ui-scripts/flatten.json" --save "$design" || exit 1
for phase in flatten flatten-reopen; do
  MITCAD_TEST_INPUT=$here/ui-scripts/$phase.mitcad-ui \
    ui_run_app "$phase" --ui=qt --no-recovery --no-mcp --open "$design"
  ui_expect_log '^TestDriver: done' "$phase: the shared steps"
  ui_expect_no_log 'TestDriver: FAIL' "$phase: no failed driver assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
  if "$cli" run "$here/ui-scripts/flatten-check.json" --open "$design" \
    > "$UI_OUT/$phase-check.log" 2>&1; then
    ui_pass "$phase: the saved design rebuilds"
  else
    cat "$UI_OUT/$phase-check.log" >&2
    ui_fail "$phase: the saved design rebuilds"
    exit 1
  fi
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Flatten of a whole cone through its base edge, saved, opened again and edited'
