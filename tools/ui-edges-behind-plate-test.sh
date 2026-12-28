#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/edges-behind-plate.mitcad-ui tools/ui-scripts/edges-behind-plate.json
# Edges of a body behind a thin plate, drawn zoomed far out (mitcad#5232):
# a 5 mm plate with a stiffener touching its back face, in the isometric
# view zoomed so that a pixel covers 10 mm (the driver's view-scale). The view's pixels on the stiffener's top
# face under the plate are the plate's face, not a dark edge, in Shaded
# with Visible Edges Only (orthographic and perspective), Wireframe with
# Visible Edges Only, and dashed at most in Shaded with Hidden Edges and
# Wireframe with Hidden Edges; the plate's own front edges still draw solid;
# the view says the edges meet the other bodies' faces at the faces' own
# depth (view/BodyStencil.hpp). The same with the stiffener selected whole
# (mitcad#5393), with a selected top edge and a selected side face of it,
# and with its faces in the timeline's hover (mitcad#5399: highlights drawn
# as objects of their own, their lines by the body stencil in the
# immediate layers; mitcad#5486: the hover checked by pixels in the four
# styles, only its x-ray of the hidden stiffener, a quarter of the hover
# colour, and its outline, opaque, showing through the plate, as
# docs/ui-conventions.md's "A hover of something hidden" says). The same
# with the stiffener selected
# (mitcad#5393): the shadow of its edges in the selection's look takes
# part in the body stencil as its edges, and nothing of it shows through
# the plate in the four styles. The input script
# tools/ui-scripts/edges-behind-plate.mitcad-ui on the design mitcad-cli
# makes from tools/ui-scripts/edges-behind-plate.json, in the Floating and
# then the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edges-behind-plate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-edges-behind-plate${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/edges-behind-plate.mitcad-ui
"$cli" run "$here/ui-scripts/edges-behind-plate.json" --save "$work/edges-behind-plate.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
# The view turns and changes its projection at once, without the glides that
# no step reads.
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  export MITCAD_TEST_CHROME=$chrome
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/edges-behind-plate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the edges behind the plate driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|View body edges" "$UI_LOG" | tail -30 >&2; ui_fail "the driver failed ($chrome)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View body edges against other bodies: at the faces' "the edges meet the other bodies' faces at their own depth ($chrome)"
  ui_expect_log 'View selected body edges against other bodies: at the faces' "the selected stiffener's edges meet the plate's faces as its edges do ($chrome)"
  ui_expect_log 'TestDriver: done' "no stiffener edge shows through the plate zoomed out ($chrome)"
done
ui_finish "UI edges behind a thin plate, zoomed out"
