#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/profile-edges.mitcad-ui tools/ui-scripts/profile-edges.json
# check-all sources: tools/cli
# Body edges as the profile of Extrude and Revolve (mitcad#5020) on macOS
# in Qt, as tools/ui-profile-edges-test.sh on Linux: the shared input
# script tools/ui-scripts/profile-edges.mitcad-ui on the design
# tools/ui-scripts/profile-edges.json makes: a countersink's top circle
# extruded and revolved, two open top edges a surface only.
# Usage: tools/ui-macos-profile-edges-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-profile-edges-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/countersink.mitcad
"$cli" run "$here/ui-scripts/profile-edges.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run profile-edges.json' >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/profile-edges.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app profile-edges --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log 'distance 5, of edges' 'the cylinder of the circle edge is added'
ui_expect_log '^Added revolve \(New Body\), full turn, of edges' 'the circle edge is revolved'
ui_expect_log 'make a surface only: use Surface Extrude' 'open edges are a surface only, in words'
ui_expect_log '^Added surface extrude of 2 edges' 'the surface of the open edges is added'
ui_expect_log '^TestDriver: done' 'Extrude and Revolve take body edges as a profile'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Extrude and Revolve of body edges'
