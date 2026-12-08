#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/commands/CommandSupport.cpp app/commands/SpatialPaths.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/features/construction/plane.rs core/model/src/features/geom_ref.rs tools/cli
# check-all sources: tools/ui-scripts/plane-along-path-pick.mitcad-ui tools/ui-scripts/plane-along-path-pick.json
# Plane Along Path with its Path picked in the view (mitcad#3700, a
# follow-up of mitcad#3529) through the real UI, the shared input script
# tools/ui-scripts/plane-along-path-pick.mitcad-ui (also run by
# tools/ui-windows-plane-along-path-pick-test.ps1 and
# tools/ui-macos-plane-along-path-pick-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/plane-along-path-pick.json): two top
# edges of a block clicked one after the other make one path, its ends
# marked Distance 0 and Distance 1; two lines of a 2D sketch clicked the
# same way make one path of two sketch curves, marked at their free ends,
# the plane halfway along; OK saves the two curves, and the saved plane
# opened for edit takes them again, Distance 0.75 moving the plane round
# the corner.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-plane-along-path-pick-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-plane-along-path-pick.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
design=$work/plane-along-path-pick.mitcad
"$cli" run "$here/ui-scripts/plane-along-path-pick.json" --save "$design" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/plane-along-path-pick.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed or the application ended'; exit 1; }
UI_RUNNER=""
ui_expect_log 'Plane Along Path Path: 2 edges' 'two edges clicked in the view make the path'
ui_expect_log 'Plane Along Path Path: 2 sketch curves' 'two sketch curves clicked in the view make the path'
ui_expect_log 'Added Plane Along Path as F4' 'OK saved the plane on the two sketch curves'
ui_expect_log 'Edited F4' 'the saved path of two sketch curves opened for edit and kept'
ui_expect_log 'TestDriver: done' 'Plane Along Path picked in the view'
ui_finish 'UI Plane Along Path picked in the view'
