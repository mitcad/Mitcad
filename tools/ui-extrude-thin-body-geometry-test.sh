#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/ProfilePicks.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/extrude.rs core/model/src/features/extrude/thin_source.rs core/model/src/features/curve_loop.rs
# check-all sources: tools/ui-scripts/extrude-thin-body-geometry.mitcad-ui tools/ui-scripts/extrude-thin-body-geometry.json
# check-all sources: tools/cli
# Thin Extrude of body geometry (mitcad#3535) through the real UI, the
# shared input script tools/ui-scripts/extrude-thin-body-geometry.mitcad-ui
# (also run by app.ui-windows-extrude-thin-body-geometry and
# app.ui-macos-extrude-thin-body-geometry) on a design that mitcad-cli
# makes (tools/ui-scripts/extrude-thin-body-geometry.json): two blocks. A
# top face picked with Type Extrude stays in Profiles when Type becomes
# Thin Extrude, and OK joins the walls around it; two edges of the other
# block's top picked with Thin Extrude show the distance arrow, and OK adds
# the wall along them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-thin-body-geometry-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-extrude-thin-body-geometry.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-thin-body-geometry.mitcad-ui
"$cli" run "$here/ui-scripts/extrude-thin-body-geometry.json" --save "$work/blocks.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/blocks.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'extrude thin body geometry driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added thin extrude (Join), distance 2, of a face' 'the walls around the face are joined'
ui_expect_log 'distance 2, along edges' 'the wall along the edges is added'
ui_expect_log 'TestDriver: done' 'Thin Extrude takes a face and body edges'
ui_finish 'UI Thin Extrude of a face and of body edges'
