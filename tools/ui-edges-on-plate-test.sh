#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/edges-on-plate.mitcad-ui tools/ui-scripts/edges-on-plate.json
# An edge lying on another body's face drawn across its whole width
# (mitcad#5450): the plate of ui-edges-behind-plate with its stiffener
# standing on the side in sight, in the isometric view. The pixels beside
# the stiffener's foot edge on the plate's side are in the Edge colour at 1
# and at 10 mm per device pixel (the second pass of a body's edges against
# the other bodies' faces compares each sample with the plate's depth at
# the line's centre, view/BodyStencil.hpp, port patch 1840), with four
# samples and without multisampling (MITCAD_VIEWPORT_AA), and the view says
# so. The input script tools/ui-scripts/edges-on-plate.mitcad-ui on the
# design mitcad-cli makes from tools/ui-scripts/edges-on-plate.json.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edges-on-plate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-edges-on-plate
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/edges-on-plate.mitcad-ui
"$cli" run "$here/ui-scripts/edges-on-plate.json" --save "$work/edges-on-plate.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
for aa in msaa4 off; do
  echo "--- $aa"
  export MITCAD_VIEWPORT_AA=$aa
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/edges-on-plate.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the edges on the plate driver timed out ($aa)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|View body edges\|Viewport MSAA" "$UI_LOG" | tail -30 >&2; ui_fail "the driver failed ($aa)"; exit 1; }
  UI_RUNNER=""
  if [ "$aa" = off ]; then
    ui_expect_log 'Viewport MSAA off (MITCAD_VIEWPORT_AA=off)' "the view draws without multisampling"
  else
    ui_expect_log 'Viewport MSAA 4 samples (MITCAD_VIEWPORT_AA=msaa4)' "the view draws with four samples"
  fi
  ui_expect_log "View body edges against other bodies: at the lines' center" "the edges meet the other bodies' faces at their centre ($aa)"
  ui_expect_log 'TestDriver: view line beside' "the foot edge is drawn over the plate's side ($aa)"
  ui_expect_log 'TestDriver: done' "the foot edge is drawn across its width ($aa)"
done
ui_finish "UI edges on a plate drawn across their width"
