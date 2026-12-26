#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/EmbossCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: geometry/src/rib.cpp
# check-all sources: tools/ui-scripts/curve-commands-curve-types.mitcad-ui tools/ui-scripts/curve-commands-curve-types.json
# check-all sources: tools/cli
# Each kind of open sketch curve in the commands that take sketch curves
# (mitcad#2730) through the real UI, the shared input script
# tools/ui-scripts/curve-commands-curve-types.mitcad-ui (also run by
# app.ui-windows-curve-commands-curve-types and
# app.ui-macos-curve-commands-curve-types) on a design that mitcad-cli makes
# (tools/ui-scripts/curve-commands-curve-types.json): a spline, an
# elliptical arc, a conic, an equation curve and an offset curve, each
# clicked in Rib and Web (each previews) and in Emboss (which says in words
# that it raises areas).
# The same curves as Sweep's and Pipe's paths:
# tools/ui-curve-commands-curve-paths-test.sh; in Surface Extrude, Surface
# Revolve and Surface Sweep: tools/ui-curve-commands-curve-surfaces-test.sh.
# The three were one test of 75 s alone and 150 s in a loaded bundle check
# (mitcad#5993: the time is the app's work in some 40 rounds, not the
# driver's tick), split so that each stays well under 100 s.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-commands-curve-types-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-commands-curve-types.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-commands-curve-types.mitcad-ui
"$cli" run "$here/ui-scripts/curve-commands-curve-types.json" --save "$work/curve-commands.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/curve-commands.mitcad"
for _ in $(seq 1 6000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve commands curve types driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Rib Curves: 1 sketch curve \[sketch curve c9 of F4\]' 'Rib takes the equation curve'
ui_expect_log 'Web Curves: 1 sketch curve \[sketch curve c5 of F5\]' 'Web takes the offset curve'
ui_expect_log 'Emboss Profiles: sketch curve c1 of F1 not taken: Emboss raises the areas' 'Emboss says why in words'
ui_expect_log 'TestDriver: done' 'each kind of curve is taken in Rib and Web and previews'
ui_finish 'UI each kind of sketch curve in Rib, Web and Emboss'
