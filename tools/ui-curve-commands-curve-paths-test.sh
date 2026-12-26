#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: geometry/src/sweep.cpp
# check-all sources: tools/ui-scripts/curve-commands-curve-paths.mitcad-ui tools/ui-scripts/curve-commands-curve-types.json
# check-all sources: tools/cli
# Each kind of open sketch curve as Sweep's and Pipe's path (mitcad#2730)
# through the real UI, the shared input script
# tools/ui-scripts/curve-commands-curve-paths.mitcad-ui (also run by
# app.ui-windows-curve-commands-curve-types and
# app.ui-macos-curve-commands-curve-types) on the design that mitcad-cli
# makes (tools/ui-scripts/curve-commands-curve-types.json): a spline, an
# elliptical arc, a conic, an equation curve and an offset curve, each
# clicked as the path; each sweep and pipe previews.
# A part of tools/ui-curve-commands-curve-types-test.sh until mitcad#5993
# split it in three, so that each stays well under 100 s in a loaded bundle
# check.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-commands-curve-paths-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-commands-curve-paths.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-commands-curve-paths.mitcad-ui
"$cli" run "$here/ui-scripts/curve-commands-curve-types.json" --save "$work/curve-commands.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/curve-commands.mitcad"
for _ in $(seq 1 6000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve commands curve paths driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sweep Path: 1 sketch curve \[sketch curve c5 of F5\]' 'Sweep takes the offset curve as its path'
ui_expect_log 'Pipe Path: 1 sketch curve \[sketch curve c9 of F4\]' 'Pipe takes the equation curve as its path'
ui_expect_log 'TestDriver: done' 'each kind of curve is taken as the path and previews'
ui_finish 'UI each kind of sketch curve as the path of Sweep and Pipe'
