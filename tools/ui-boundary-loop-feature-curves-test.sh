#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/features/boundary_surface.rs core/model/src/features/blend_curve.rs
# check-all sources: core/model/src/features/composite_curve.rs geometry/src/surface_fills.cpp tools/cli
# check-all sources: tools/ui-scripts/boundary-loop-feature-curves.mitcad-ui tools/ui-scripts/boundary-loop-feature-curves.json
# check-all sources: tools/ui-scripts/boundary-loop-feature-curves-reopened.mitcad-ui
# Boundary Surface's Fill a Loop through curve features (mitcad#4714,
# GitHub mitcad/Mitcad#1623) through the real UI, the input script
# tools/ui-scripts/boundary-loop-feature-curves.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/boundary-loop-feature-curves.json: two
# flat surfaces and two Blend Curves between their corners; a flat square
# and a Composite Curve across it): the blends clicked into Boundary
# Curves and the surfaces' edges into Boundary Edges at G1, previewed and
# added; the square guided by the Composite Curve clicked on the timeline
# into Guide Curves; a blend changed to Curvature and the fill made again;
# saved. Then the saved design opened again
# (tools/ui-scripts/boundary-loop-feature-curves-reopened.mitcad-ui): Edit
# Feature brings back each fill's curve features and continuity, and OK
# keeps them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-boundary-loop-feature-curves-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-boundary-loop-feature-curves.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1

# run_script script design: the input script on the design, to its end.
run_script() {
  export MITCAD_TEST_INPUT=$1
  ui_start_app --ui=qt --no-mcp --open "$2"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'boundary loop feature curves driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

"$cli" run "$here/ui-scripts/boundary-loop-feature-curves.json" --save "$work/bridge.mitcad" || exit 1
ui_start_display

echo "--- Fill a Loop through two blends and two surfaces' edges, and a loop guided by a curve feature"
run_script "$here/ui-scripts/boundary-loop-feature-curves.mitcad-ui" "$work/bridge.mitcad"
ui_expect_log 'Boundary Surface Boundary Curves: 2 features' 'both blends taken as boundary curves'
ui_expect_log 'Added boundary surface filling 2 curves and the open edges of 0 faces' 'the bridge added'
ui_expect_log 'Boundary Surface Guide Curves: 1 feature' 'the composite curve taken as a guide'
ui_expect_log 'through 1 guide curves' 'the guided loop added'
ui_expect_log 'TestDriver: done' 'Boundary Surface Fill a Loop through curve features'

echo "--- The saved design opened again: Edit Feature brings back the curve features and continuity"
run_script "$here/ui-scripts/boundary-loop-feature-curves-reopened.mitcad-ui" "$work/bridge.mitcad"
ui_expect_log 'Edited F9' 'the bridge reopened and kept'
ui_expect_log 'Edited F10' 'the guided loop reopened and kept'
ui_expect_log 'TestDriver: done' 'Fill a Loop through curve features reopened'

ui_finish 'UI Boundary Surface Fill a Loop through curve features'
