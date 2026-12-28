#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/view/PickListView.cpp app/framework/CommandSessionHover.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/hover-behind-plate.mitcad-ui tools/ui-scripts/hover-behind-plate.json
# The bodies' own faces and the hovers behind a thin plate, seen zoomed far
# out at a shallow angle (mitcad#7106): the plate and the stiffener of
# tools/ui-scripts/hover-behind-plate.json along (-0.457, 0.785, -0.419) at
# 10 mm per device pixel. Over the stiffener's top edge the plate keeps its
# own color in the shaded styles, with nothing hovered and with the
# stiffener's side face or top edge hovered beside the plate, where the
# hover shows; the Browser's hover and the revealed body's edges meet the
# plate's own depth too. The selection is
# tools/ui-selection-behind-plate-test.sh's.
# The input script tools/ui-scripts/hover-behind-plate.mitcad-ui, in the
# Floating layout (the layouts draw the view alike).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hover-behind-plate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-hover-behind-plate
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/hover-behind-plate.mitcad-ui
"$cli" run "$here/ui-scripts/hover-behind-plate.json" --save "$work/hover-behind-plate.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
export MITCAD_TEST_CHROME=floating
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/hover-behind-plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the hover behind the plate driver timed out"; exit 1; }
wait "$UI_RUNNER" || {
  grep -n "TestDriver\|View body faces\|View hover\|View body edges\|Visual style\|Browser hover" "$UI_LOG" | tail -40 >&2
  ui_fail "the driver failed"
  exit 1
}
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "nothing of the stiffener or its hover shows through the plate at a shallow angle"
ui_finish "UI faces and hovers behind a thin plate at a shallow angle"
