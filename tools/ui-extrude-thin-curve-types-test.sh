#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SketchCurvePicks.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: app/OcctViewer.cpp geometry/src/sweep.cpp
# check-all sources: tools/ui-scripts/extrude-thin-curve-types.mitcad-ui tools/ui-scripts/extrude-thin-curve-types.json
# check-all sources: tools/cli
# Each kind of sketch curve clicked in Extrude (mitcad#2594) through the
# real UI, the shared input script
# tools/ui-scripts/extrude-thin-curve-types.mitcad-ui (also run by
# app.ui-windows-extrude-thin-curve-types and
# app.ui-macos-extrude-thin-curve-types) on a design that mitcad-cli makes
# (tools/ui-scripts/extrude-thin-curve-types.json): each open curve with
# Type left as Extrude (the click sets Thin Extrude) and with Thin Extrude
# set first, each closed curve with Thin Extrude, and each wall previews.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-thin-curve-types-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-extrude-thin-curve-types.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-thin-curve-types.mitcad-ui
"$cli" run "$here/ui-scripts/extrude-thin-curve-types.json" --save "$work/curve-types.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/curve-types.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'extrude thin curve types driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Extrude Profiles: .*sketch curve c1 of F9' 'the spline through points is taken'
ui_expect_log 'Extrude Profiles: 2 sketch curves' 'the spline and the line joined are taken'
ui_expect_log 'TestDriver: done' 'each kind of sketch curve is taken and its wall previews'
ui_finish 'UI each kind of sketch curve in Thin Extrude'
