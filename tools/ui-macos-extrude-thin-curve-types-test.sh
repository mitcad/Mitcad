#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/extrude-thin-curve-types.mitcad-ui tools/ui-scripts/extrude-thin-curve-types.json
# check-all sources: tools/cli
# Each kind of sketch curve clicked in Extrude (mitcad#2594) on macOS in
# Qt, as tools/ui-extrude-thin-curve-types-test.sh on Linux: the shared
# input script tools/ui-scripts/extrude-thin-curve-types.mitcad-ui on the
# design tools/ui-scripts/extrude-thin-curve-types.json makes: each open
# curve with Type left as Extrude and with Thin Extrude set first, each
# closed curve with Thin Extrude, and each wall previews.
# Usage: tools/ui-macos-extrude-thin-curve-types-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-extrude-thin-curve-types-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=900
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/curve-types.mitcad
"$cli" run "$here/ui-scripts/extrude-thin-curve-types.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run extrude-thin-curve-types.json' >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/extrude-thin-curve-types.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app extrude-thin-curve-types --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log '^Extrude Profiles: 2 sketch curves' 'the spline and the line joined are taken'
ui_expect_log '^TestDriver: done' 'each kind of sketch curve is taken and its wall previews'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt each kind of sketch curve in Thin Extrude'
