#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp core/model-api/src/analysis.rs
# check-all sources: core/cpp/bridge/analysis.cpp geometry/src/datum.cpp tools/cli
# Measure on a hole's rim that is no circle (mitcad#6404, MitCad Cloud
# report #2381), through the real UI, on a synthetic body mitcad-cli makes
# in the reported sizes: a ball of radius 6.5 mm (F1.b0) with a 6.2 mm hole
# into its front (F2), the hole's axis 0.1 mm off the ball's centre.
#   1. The rim picked: Cylinder diameter 6.2 mm and Cylinder radius 3.1 mm,
#      the hole's wall's own, before the edge's Length, in the panel and in
#      the view's label (before: the Length alone); the title still says
#      spline edge, with no Circumference and no Center.
#   2. The hole's wall picked after it: the wall's Diameter as before, the
#      rim's rows kept.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-rim-wall-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-measure-rim-wall.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/ball.mitcad
RIM='edge F1.b0/E{F1:side0|F2:side0}'
WALL='face F1.b0/F2:side0'

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "uid": "F1", "def": {"type": "sphere", "plane": "xy", "center": [0, 0],
    "diameter": 13, "operation": "new_body"}},
  {"cmd": "add_feature", "uid": "F2", "def": {"type": "cylinder",
    "plane": {"origin": [0.1, -10, 0], "normal": [0, 1, 0], "x_axis": [1, 0, 0]},
    "center": [0, 0], "diameter": 6.2, "height": 10, "operation": "cut", "participants": ["F1.b0"]}},
  {"expect": {"feature": "F2", "status": "ok"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6

echo "--- 1. The rim: the hole's diameter and radius, and the edge's length"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "Measure started"
ui_expect_new "Pick places:" "where the edges are picked"
ui_step "pick the rim"                     ui_click_pick "$RIM"
ui_expect_new "Measure Selection 1: 1 edge" "the rim picked"
ui_expect_new "Panel Measure result Selection 1: spline edge: Cylinder diameter = 6.2 mm, Cylinder radius = 3.1 mm, Length = 19.4" \
  "the wall's diameter and radius in the panel, the edge titled as before"
row=$(grep -F "Panel Measure result Selection 1: spline edge: " "$UI_LOG" | tail -1)
[[ $row =~ Length\ =\ [0-9.]+\ mm$ ]] || ui_fail "the rim has rows after its Length: $row"
echo "ok   no Circumference and no Center on the rim"
ui_expect_new "Measure readout: 0 lines (), 1 callouts (pick1: Cylinder diameter = 6.2 mm, Cylinder radius = 3.1 mm, Length = 19.4" \
  "the same in the view's label"

echo "--- 2. The hole's wall as the second pick"
ui_mark
ui_step "pick the hole's wall"             ui_click_pick "$WALL"
ui_expect_new "Measure Selection 2: 1 face" "the wall picked"
ui_expect_new "Panel Measure result Selection 2: cylindrical face: Diameter = 6.2 mm, Radius = 3.1 mm, Area = " \
  "the wall's own diameter and radius"
ui_expect_new "Panel Measure result Selection 1: spline edge: Cylinder diameter = 6.2 mm" "the rim's rows kept"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI measure rim wall test"
