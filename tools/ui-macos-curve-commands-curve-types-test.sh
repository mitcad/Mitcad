#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/commands/EmbossCommands.cpp
# check-all sources: tools/ui-scripts/curve-commands-curve-types.mitcad-ui tools/ui-scripts/curve-commands-curve-types.json
# check-all sources: tools/ui-scripts/curve-commands-curve-paths.mitcad-ui tools/ui-scripts/curve-commands-curve-surfaces.mitcad-ui
# check-all sources: tools/cli
# Each kind of open sketch curve in the commands that take sketch curves
# (mitcad#2730) on macOS in Qt, as tools/ui-curve-commands-curve-types-test.sh
# on Linux: the shared input script
# tools/ui-scripts/curve-commands-curve-types.mitcad-ui on the design
# tools/ui-scripts/curve-commands-curve-types.json makes: a spline, an
# elliptical arc, a conic, an equation curve and an offset curve in Rib,
# Web, Sweep, Pipe, Surface Extrude, Surface Revolve and Surface Sweep
# (each previews) and in Emboss (which says why it takes none).
# Usage: tools/ui-macos-curve-commands-curve-types-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-curve-commands-curve-types-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=1500
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/curve-commands.mitcad
"$cli" run "$here/ui-scripts/curve-commands-curve-types.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run curve-commands-curve-types.json' >&2; exit 1; }
# The shared steps are three scripts since mitcad#5993 split them for the
# Linux tests' time (Rib, Web and Emboss; Sweep's and Pipe's paths; the
# surface commands): each runs in an app of its own, in turn.
MITCAD_TEST_INPUT=$here/ui-scripts/curve-commands-curve-types.mitcad-ui \
  ui_run_app curve-commands-curve-types --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log '^Rib Curves: 1 sketch curve \[sketch curve c9 of F4\]' 'Rib takes the equation curve'
ui_expect_log '^TestDriver: done' 'each kind of curve is taken in Rib and Web and previews'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step in Rib, Web and Emboss'
MITCAD_TEST_INPUT=$here/ui-scripts/curve-commands-curve-paths.mitcad-ui \
  ui_run_app curve-commands-curve-paths --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log '^Sweep Path: 1 sketch curve \[sketch curve c5 of F5\]' 'Sweep takes the offset curve as its path'
ui_expect_log '^TestDriver: done' 'each kind of curve is taken as the path and previews'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step in Sweep and Pipe'
MITCAD_TEST_INPUT=$here/ui-scripts/curve-commands-curve-surfaces.mitcad-ui \
  ui_run_app curve-commands-curve-surfaces --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log '^Surface Sweep Profiles: 1 sketch curve \[sketch curve c9 of F4\]' 'Surface Sweep takes the equation curve'
ui_expect_log '^TestDriver: done' 'each kind of curve is taken in each surface command and previews'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step in the surface commands'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt each kind of sketch curve in the commands that take sketch curves'
