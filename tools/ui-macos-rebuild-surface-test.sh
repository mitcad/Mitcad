#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/RebuildSurfaceCommand.cpp app/framework/Command.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/rebuild-surface.mitcad-ui
# check-all sources: tools/ui-scripts/rebuild-surface.json tools/ui-scripts/rebuild-surface-check.json
# Rebuild Surface (mitcad#6976, Surface > Modify): the shared input script of
# tools/ui-rebuild-surface-test.sh in the Qt frontend, the saved design
# checked with rebuild-surface-check.json.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-rebuild-surface-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/rebuild-surface.mitcad
"$cli" run "$here/ui-scripts/rebuild-surface.json" --save "$design" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/rebuild-surface.mitcad-ui \
  ui_run_app rebuild-surface --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log '^TestDriver: done' 'the shared steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
if "$cli" run "$here/ui-scripts/rebuild-surface-check.json" --open "$design" > "$UI_OUT/check.log" 2>&1; then
  ui_pass 'the saved design rebuilds'
else
  cat "$UI_OUT/check.log" >&2
  ui_fail 'the saved design rebuilds'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Rebuild Surface of a dense blend, its readout, a chosen net, added and reopened'
