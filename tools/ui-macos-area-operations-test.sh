#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp app/framework/CommandSession.cpp
# check-all sources: app/browser/TimelineWidget.cpp app/browser/DocumentSnapshot.cpp tools/cli
# check-all sources: tools/ui-scripts/area-operations.mitcad-ui tools/ui-scripts/area-operations.json
# New Bodies and New Components of Extrude and Revolve (mitcad#7513) on
# macOS, through the test driver (tools/ui-scripts/area-operations.mitcad-ui,
# the same script as the Linux and Windows tests'), Docked and Floating.
# Usage: tools/ui-macos-area-operations-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-area-operations}"
UI_TIMEOUT=150
mkdir -p "$UI_OUT/files"
design=$UI_OUT/files/area-operations.mitcad
"$2" run "$here/ui-scripts/area-operations.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

for layout in docked floating; do
  echo "--- $layout"
  MITCAD_TEST_WORK=$UI_OUT/files \
    MITCAD_TEST_INPUT=$here/ui-scripts/area-operations.mitcad-ui \
    ui_run_app "area-operations-$layout" --ui=qt --no-recovery --no-mcp --chrome=$layout --open "$design"
  ui_expect_log 'TestDriver: done' "$layout: a component and a body of each area, by Extrude and Revolve"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed driver assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
