#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/MainWindow.cpp
# check-all sources: tools/ui-scripts/hover-after-style.mitcad-ui tools/ui-scripts/edges-behind-plate.json
# The timeline's hover of a body in sight after a change of the visual
# style (mitcad#5486): on the plate test design (a 5 mm plate with a
# stiffener behind it, tools/ui-scripts/edges-behind-plate.json) at 10 mm
# per pixel, the hover of the plate's step tints the plate toward the
# hover colour in Shaded with Visible Edges Only: first, after a change to
# Wireframe with Hidden Edges and back, and after the stiffener's step was
# hovered in Wireframe with Hidden Edges and the style changed back (where
# ui-edges-behind-plate saw the plate keep only the faint see-through copy,
# without the tint in sight). The view logs how the hover's faces in sight
# are drawn ("View hover faces in sight: …"). The input script
# tools/ui-scripts/hover-after-style.mitcad-ui, in the Floating layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hover-after-style-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-hover-after-style
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/hover-after-style.mitcad-ui
"$cli" run "$here/ui-scripts/edges-behind-plate.json" --save "$work/hover-after-style.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
export MITCAD_TEST_CHROME=floating
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/hover-after-style.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the hover after a style change driver timed out"; exit 1; }
wait "$UI_RUNNER" || {
  grep -n "TestDriver\|View hover faces\|View highlight\|Visual style" "$UI_LOG" | tail -40 >&2
  ui_fail "the driver failed"
  exit 1
}
UI_RUNNER=""
# (ui_expect_log matches a fixed string, not a pattern.)
ui_expect_log 'View hover faces in sight: on F2.b0 ' "the plate's hover faces lie on the plate"
ui_expect_log 'TestDriver: done' "the plate's hover tints it in sight after a style change"
ui_finish "UI timeline hover in sight after a style change"
