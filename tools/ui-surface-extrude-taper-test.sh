#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp tools/cli
# check-all sources: core/model/src/features/extrude.rs core/model/src/features/path.rs geometry/src/leaning_sheet.cpp
# check-all sources: tools/ui-scripts/surface-extrude-taper.mitcad-ui tools/ui-scripts/surface-extrude-taper.json
# Surface Extrude's Taper Angle and Taper Angle 2 (mitcad#6980, GitHub
# mitcad/Mitcad#1960) through the real UI, on a design that mitcad-cli
# makes (tools/ui-scripts/surface-extrude-taper.json: a circle and an open
# spline): a profile and a curve extruded at 3 degrees, reopened from the
# timeline with the taper shown, and the curve's extrusion edited to Two
# Sides with a taper of its own on side two. The steps are
# tools/ui-scripts/surface-extrude-taper.mitcad-ui, which
# tools/ui-windows-surface-extrude-taper-test.ps1 runs on Windows.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-extrude-taper-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-surface-extrude-taper.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/surface-extrude-taper.mitcad-ui
"$cli" run "$here/ui-scripts/surface-extrude-taper.json" --save "$work/taper.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/taper.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'surface extrude taper driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Added surface extrude of 1 profiles and 0 curves' 'a tapered extrusion of a profile added'
ui_expect_log 'Added surface extrude of 0 profiles and 1 curves' 'a tapered extrusion of an open curve added'
ui_expect_log 'Edited F4' 'the curve took two sides with a taper each'
ui_expect_log 'TestDriver: done' 'the tapers were shown again and every step ran'
ui_finish 'UI Surface Extrude taper'
