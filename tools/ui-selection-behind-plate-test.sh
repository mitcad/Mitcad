#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/view/BodyFills.hpp app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/selection-behind-plate.mitcad-ui tools/ui-scripts/selection-behind-plate.json
# A selection behind a thin plate, seen zoomed far out at a shallow angle
# (mitcad#7104): the plate and the stiffener of
# tools/ui-scripts/selection-behind-plate.json along (-0.457, 0.785, -0.419) at
# 10 mm per device pixel. Nothing of the stiffener shows on the plate over
# its top edge in the four edge styles: its own edges, its selected side
# face's fill and boundary, the whole stiffener selected, and the tint in
# sight of the timeline's hover, also of a step that made two bodies; from
# below, where it is in sight, each still shows on it. The isometric view is
# tools/ui-edges-behind-plate-test.sh's.
# The input script tools/ui-scripts/selection-behind-plate.mitcad-ui, in the
# Floating layout (the layouts draw the view alike).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-behind-plate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-selection-behind-plate
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/selection-behind-plate.mitcad-ui
"$cli" run "$here/ui-scripts/selection-behind-plate.json" --save "$work/selection-behind-plate.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
export MITCAD_TEST_CHROME=floating
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/selection-behind-plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the selection behind the plate driver timed out"; exit 1; }
wait "$UI_RUNNER" || {
  grep -n "TestDriver\|View fills\|View highlight\|View body edges\|Visual style" "$UI_LOG" | tail -40 >&2
  ui_fail "the driver failed"
  exit 1
}
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "nothing of the stiffener shows through the plate at a shallow angle"
ui_finish "UI selection behind a thin plate at a shallow angle"
