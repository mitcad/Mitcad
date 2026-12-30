#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: app/framework/TestDriverModel.cpp core/model-api/src/drawing_local_depth.rs
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_annotations.rs
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing core/model-drawing/src geometry/src/drawing.cpp
# check-all sources: tools/ui-scripts/drawing-local-section-depth.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-local-section-depth.json
# A local section's depth picked on a view across it and its view panel's
# edits (mitcad#3930, follow-up of mitcad#3854) through the real UI, the
# input script tools/ui-scripts/drawing-local-section-depth.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-local-section-depth.json:
# a stepped block with two holes, its front view and the view projected to
# its right), run in the Floating layout (Docked in this test's twin):
# Section View › Local Section with Local Section Depth From Picked on a
# View, the boundary drawn on the front view and the depth clicked at a
# hole's centre on the side view; from the view's panel Pick Depth Again
# (the step's riser) and Draw Boundary Again (a triangle); Undo restores
# each, and the local section itself.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-local-section-depth-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-local-section-depth.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-local-section-depth.mitcad-ui
printf '%s\n' '{"query": "drawing", "drawing": "D1", "geometry": false}' > "$work/views-query.json"
"$cli" run "$here/ui-scripts/drawing-local-section-depth.json" --save "$work/block.mitcad" \
  --query "$work/views-query.json" "$work/views.json" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

# The sheet points the script clicks (mm), from where the drawing query
# places the views: the front view (third angle, looking along +Y) draws
# the block's (x, z) at its place plus (x, z) times its scale, the view to
# its right (looking along -X) its (y, z) the same way.
points=$(python3 -I -c '
import json, sys
sheet = json.load(open(sys.argv[1]))["sheets"][0]
views = {v["id"]: v for v in sheet["views"]}
front, side = views[1], views[2]
assert sheet.get("projection", "third_angle") == "third_angle", sheet.get("projection")
assert front.get("direction") == "front" and not front.get("rotation"), front
assert side.get("side") == "right" and not side.get("rotation"), side
def at(view, u, v):
    return "%.3f %.3f" % (view["place"][0] + view["scale"] * u, view["place"][1] + view["scale"] * v)
# The rectangle (x 10 to 50, z 1 to 19) and the triangle inside it on the
# front view; the hole at y 10, z 6 and the riser at y 20 (z 25) on the side view.
print(at(front, 10, 1), at(front, 50, 1), at(front, 50, 19), at(front, 10, 19),
      at(front, 15, 2), at(front, 45, 2), at(front, 30, 18),
      at(side, 10, 6), at(side, 20, 25))
' "$work/views.json") || ui_fail 'the views of the drawing not read'
read -r C1_X C1_Y C2_X C2_Y C3_X C3_Y C4_X C4_Y N1_X N1_Y N2_X N2_Y N3_X N3_Y H1_X H1_Y RISER_X RISER_Y <<< "$points"
[ -n "${RISER_Y:-}" ] || ui_fail "the sheet points not worked out: $points"
export C1_X C1_Y C2_X C2_Y C3_X C3_Y C4_X C4_Y N1_X N1_Y N2_X N2_Y N3_X N3_Y H1_X H1_Y RISER_X RISER_Y
echo "ok   a stepped block with two holes, its front view and the view to its right (the hole's centre at $H1_X, $H1_Y)"
ui_start_display

# run <layout name> [app arguments...]: the input script once in a layout.
run() {
  local layout=$1
  shift
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$work/block.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "local section depth driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log '"add_local_section":' "the local section cut ($layout)"
  ui_expect_log 'Drawing local section 1 of view 1: depth picked' "its depth picked again from the panel ($layout)"
  ui_expect_log 'Drawing local section 1 of view 1: boundary drawn again' "its boundary drawn again ($layout)"
  ui_expect_log 'TestDriver: done' "the depth picked on the side view, picked again, the boundary drawn again, each undone ($layout)"
  UI_RUNNER=""
}

if ui_layout_part docked; then
  run Docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run Floating --chrome=floating
fi
ui_finish 'UI drawing local section depth'
