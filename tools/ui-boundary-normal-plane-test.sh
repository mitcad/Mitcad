#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/features/boundary_surface.rs geometry/src/surface_fills.cpp
# check-all sources: core/cpp/bridge/surface_fills.cpp tools/cli
# check-all sources: tools/ui-scripts/boundary-normal-plane.mitcad-ui tools/ui-scripts/boundary-normal-plane.json
# Boundary Surface leaving a mirror plane at right angles (mitcad#6981,
# GitHub mitcad/Mitcad#1961) through the real UI, the input script
# tools/ui-scripts/boundary-normal-plane.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/boundary-normal-plane.json): a
# network's Own Continuity row with Meets Normal to Plane and XZ picked,
# added, reopened and set to G2; a loop's Normal to Plane row, added and
# reopened.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-boundary-normal-plane-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-boundary-normal-plane.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1

"$cli" run "$here/ui-scripts/boundary-normal-plane.json" --save "$work/half.mitcad" || exit 1
ui_start_display

echo "--- A network and a loop square to XZ, added and reopened"
export MITCAD_TEST_INPUT=$here/ui-scripts/boundary-normal-plane.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/half.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'boundary normal plane driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'own continuity g1 normal to plane' 'the network added square to the plane'
ui_expect_log 'Edited F6' 'the network reopened and set to G2'
ui_expect_log 'faces, normal to 1 planes' 'the loop added square to the plane'
ui_expect_log 'Edited F7' 'the loop reopened and kept'
ui_expect_log 'TestDriver: done' 'Boundary Surface normal to a plane'

ui_finish 'UI Boundary Surface normal to a plane'
