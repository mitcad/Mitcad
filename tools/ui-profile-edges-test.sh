#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp app/commands/ProfilePicks.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/extrude.rs core/model/src/features/extrude/profile_edges.rs core/model/src/features/extrude/thin_source.rs core/model/src/features/revolve.rs core/model/src/features/curve_loop.rs
# check-all sources: tools/ui-scripts/profile-edges.mitcad-ui tools/ui-scripts/profile-edges.json
# check-all sources: tools/cli
# Body edges as the profile of Extrude and Revolve (mitcad#5020, GitHub
# #1665) through the real UI, the shared input script
# tools/ui-scripts/profile-edges.mitcad-ui (also run by
# app.ui-windows-profile-edges and app.ui-macos-profile-edges) on a design
# that mitcad-cli makes (tools/ui-scripts/profile-edges.json): a block with
# a countersunk hole. Its top circle picked in Extrude's Profiles with Type
# Extrude makes a cylinder on the face, in Revolve's a torus about a picked
# top edge; two open top edges are a surface only in Extrude, in words, and
# Surface Extrude adds the surface along them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-profile-edges-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-profile-edges.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/profile-edges.mitcad-ui
"$cli" run "$here/ui-scripts/profile-edges.json" --save "$work/countersink.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/countersink.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'profile edges driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'distance 5, of edges' 'the cylinder of the circle edge is added'
ui_expect_log 'Added revolve (New Body), full turn, of edges' 'the circle edge is revolved'
ui_expect_log 'make a surface only: use Surface Extrude' 'open edges are a surface only, in words'
ui_expect_log 'Added surface extrude of 2 edges' 'the surface of the open edges is added'
ui_expect_log 'TestDriver: done' 'Extrude and Revolve take body edges as a profile'
ui_finish 'UI Extrude and Revolve of body edges'
