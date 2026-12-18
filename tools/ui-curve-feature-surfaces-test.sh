#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/ExtrudeCommands.cpp
# check-all sources: app/commands/SweepCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/features/sheet_curves.rs core/model/src/features/extrude.rs
# check-all sources: core/model/src/features/revolve.rs core/model/src/features/loft.rs
# check-all sources: core/model/src/features/surface_sweeps.rs tools/cli
# check-all sources: tools/ui-scripts/curve-feature-surfaces.mitcad-ui tools/ui-scripts/curve-feature-surfaces.json
# Surface Extrude, Surface Revolve and Surface Loft of a curve feature's
# curve (mitcad#5021, GitHub mitcad/Mitcad#1670) through the real UI: the
# input script tools/ui-scripts/curve-feature-surfaces.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/curve-feature-surfaces.json:
# a box and two Intersection Curves, its sections at z 5 and z 8). The
# first curve feature clicked in the solid Extrude is refused with the
# hint to use Surface Extrude or a sketch; clicked in Surface Extrude along
# the Z axis, in Surface Revolve about the X axis and with the second one
# in Surface Loft, each previewed and added; saved.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-feature-surfaces-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-feature-surfaces.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1

"$cli" run "$here/ui-scripts/curve-feature-surfaces.json" --save "$work/sections.mitcad" || exit 1
ui_start_display

echo "--- Curve features in Extrude, Surface Extrude, Surface Revolve and Surface Loft"
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-feature-surfaces.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/sections.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve feature surfaces driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'not taken: A curve feature.s curve is no profile' 'the solid Extrude refuses a curve feature in words'
ui_expect_log 'Added surface extrude of 0 profiles and 1 curves' 'the curve feature extruded as a surface'
ui_expect_log 'Added surface revolve of 0 profiles and 1 curves' 'the curve feature revolved as a surface'
ui_expect_log 'Added surface loft through 2 sections' 'the two curve features lofted'
ui_expect_log 'TestDriver: done' 'curve features in the surface commands'

ui_finish 'UI curve features in Surface Extrude, Surface Revolve and Surface Loft'
