#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/ProfilePicks.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/extrude-thin-body-geometry.mitcad-ui tools/ui-scripts/extrude-thin-body-geometry.json
# check-all sources: tools/cli
# Thin Extrude of body geometry (mitcad#3535) on macOS in Qt, as
# tools/ui-extrude-thin-body-geometry-test.sh on Linux: the shared input
# script tools/ui-scripts/extrude-thin-body-geometry.mitcad-ui on the
# design tools/ui-scripts/extrude-thin-body-geometry.json makes: a top face
# carried into Thin Extrude and two edges of the other block's top.
# Usage: tools/ui-macos-extrude-thin-body-geometry-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-extrude-thin-body-geometry-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/blocks.mitcad
"$cli" run "$here/ui-scripts/extrude-thin-body-geometry.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run extrude-thin-body-geometry.json' >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/extrude-thin-body-geometry.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app extrude-thin-body-geometry --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log '^Added thin extrude \(Join\), distance 2, of a face' 'the walls around the face are joined'
ui_expect_log 'distance 2, along edges' 'the wall along the edges is added'
ui_expect_log '^TestDriver: done' 'Thin Extrude takes a face and body edges'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Thin Extrude of a face and of body edges'
