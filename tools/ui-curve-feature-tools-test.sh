#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DocumentSnapshot.hpp app/browser/DocumentSnapshot.cpp app/MainWindow.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/commands/CommandSupport.cpp app/commands/SurfaceCommands.cpp
# check-all sources: app/commands/FaceCommands.cpp app/commands/SweepCommands.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/cut_tool.rs core/model/src/features/trim_surface.rs
# check-all sources: core/model/src/features/split_face.rs core/model-api/src/lib.rs geometry/src/surface_edits.cpp
# check-all sources: tools/ui-scripts/curve-feature-tools.mitcad-ui tools/ui-scripts/curve-feature-tools.json tools/cli
# Offset Curve and Curve on Face as curve features (mitcad#5358, GitHub
# mitcad/Mitcad#1727) through the real UI: the shared input script
# tools/ui-scripts/curve-feature-tools.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/curve-feature-tools.json): both under
# the Browser's Construction folder with a light bulb, hovered and selected
# in the view with no command, OffsetCurve1 highlighted as a selected line
# from its Browser row, both taken by Sweep's Path and Boundary Surface's
# Boundary Curves; Trim of a surface wall along the Curve on Face drawn on
# it, lengthened to the wall's edges, the clicked piece kept; Split Face of
# a cylinder's side along the Offset Curve round it; both reopened with
# their tool.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-feature-tools-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-feature-tools.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-feature-tools.mitcad-ui
design=$work/curve-feature-tools.mitcad
"$cli" run "$here/ui-scripts/curve-feature-tools.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve-feature-tools driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Visibility Root/Construction/OffsetCurve1: hidden' 'the Offset Curve has a light bulb under Construction'
ui_expect_log 'Idle hover: feature F3' 'the Offset Curve hovers in the view with no command'
ui_expect_log 'Idle hover: feature F6' 'the Curve on Face hovers in the view with no command'
ui_expect_log 'View highlight places: feature F3 at' 'the Offset Curve highlighted from its Browser row'
ui_expect_log 'Sweep Path: 1 feature [feature F3]' "Sweep's Path takes the Offset Curve"
ui_expect_log 'Boundary Surface Boundary Curves: 2 features' "Boundary Surface's Boundary Curves take both"
ui_expect_log 'Added trim keeping 1 pieces' 'the wall trimmed along the Curve on Face'
ui_expect_log 'Added split face of 1 face(s)' "the cylinder's side split along the Offset Curve"
ui_expect_log 'TestDriver: done' 'curve features (mitcad#5358): every step of the script'
ui_finish 'UI curve-feature-tools'
