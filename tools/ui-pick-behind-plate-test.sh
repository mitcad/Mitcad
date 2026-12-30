#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp
# check-all sources: tools/ui-scripts/pick-behind-plate.mitcad-ui tools/ui-scripts/pick-behind-plate.json
# Edges behind a thin plate, zoomed out (mitcad#5209): a 5 mm plate with a
# stiffener touching its back face, in the isometric view fitted so that a
# pixel covers about 2.5 mm. A click on the plate above the stiffener takes
# the plate's top face, not an edge behind it, in Shaded with Visible
# Edges Only (orthographic and perspective), Shaded with Hidden Edges and
# the two paper Wireframe styles; a click beside the plate's own top edge
# takes that edge; plain Wireframe still takes the stiffener; the view
# shows the plate's face where the stiffener's edge lies under it. The
# input script tools/ui-scripts/pick-behind-plate.mitcad-ui on the design
# mitcad-cli makes from tools/ui-scripts/pick-behind-plate.json, in the
# Floating and then the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-behind-plate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-pick-behind-plate.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/pick-behind-plate.mitcad-ui
"$cli" run "$here/ui-scripts/pick-behind-plate.json" --save "$work/pick-behind-plate.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  export MITCAD_TEST_CHROME=$chrome
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/pick-behind-plate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the pick behind the plate driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "a click on a thin plate takes the plate, not the edges behind it ($chrome)"
done
ui_finish "UI pick of a thin plate over a stiffener, zoomed out"
