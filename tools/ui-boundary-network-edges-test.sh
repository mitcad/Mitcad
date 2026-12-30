#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Selection.cpp app/framework/OpeningEdges.cpp
# check-all sources: core/model/src/features/boundary_surface.rs core/model/src/features/sheet_edges.rs
# check-all sources: geometry/src/surface_fills.cpp tools/cli
# Boundary Surface's Network of body edges (mitcad#3534, GitHub
# mitcad/Mitcad#1192) through the real UI, on a design that mitcad-cli
# makes: Boundary Surface › Type › Network: a surface body of an extruded
# spline (two curved open edges, two straight ones) runs through four
# clicks: the curved pair in Curves One Way, the straight pair in Crossing
# Curves; reopened it previews again and saves the same curves in the same
# order. Open edges with a 3D sketch's line. A box's named edges, two each
# way; a 3D sketch's line far off among them first: the panel says that the
# curves do not meet, and a second click takes the line out again. The
# saved definitions hold one entry per click, in click order: an open edge
# by its opening and a point on it, a named edge by its name, a sketch
# curve by its sketch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-boundary-network-edges-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-boundary-network-edges.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# Sketch1 (F1): a spline (c1) from (0, 0) to (40, 0); Extrude1 (F2): its
# surface 30 mm each way (F2.b0: the curved open edges at z = -30 and 30,
# the straight ones at x = 0 and 40); Box1 (F3); 3DSketch1 (F4): a line
# (c3) across the straight edges at z = 10; 3DSketch2 (F5): a line (c3)
# far from everything.
cat > "$WORK/network.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.spline", "sketch": "F1", "points": [[0, 0], [20, 8], [40, 0]]},
  {"cmd": "add_feature", "def": {"type": "extrude", "curves": {"sketch": "F1", "curves": ["c1"]},
   "extent": {"type": "symmetric", "distance": 30}, "operation": "new_body", "surface": true}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [60, 0], "length": 20, "width": 10,
   "height": 5, "operation": "new_body"}},
  {"cmd": "sketch3d.create"},
  {"cmd": "sketch3d.add_line", "sketch": "F4", "start": [-5, 0, 10], "end": [45, 0, 10]},
  {"cmd": "sketch3d.create"},
  {"cmd": "sketch3d.add_line", "sketch": "F5", "start": [100, 100, 50], "end": [110, 100, 50]}
]
EOF
NET=$WORK/network.mitcad
"$CLI" run "$WORK/network.json" --save "$NET" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli network"; }

# expect_file file 'python expression of doc' expected what
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}

# expect_row INPUT shown|hidden description: Boundary Surface's panel row
# INPUT as the panel laid it out last.
expect_row() {
  local line=""
  for _ in $(seq 1 30); do
    line=$(grep -F "Panel Boundary Surface input $1 at " "$UI_LOG" | tail -1)
    if [ "$2" = hidden ]; then
      [[ $line == *"(hidden)" ]] && { echo "ok   $3"; return; }
    else
      [ -n "$line" ] && [[ $line != *"(hidden)" ]] && { echo "ok   $3"; return; }
    fi
    sleep 0.2
  done
  ui_fail "$3: Panel Boundary Surface input $1 is not $2 (${line:-never laid out})"
}

# The name of the last logged edge pick whose name holds both faces.
edge_of() {
  grep -F "Pick edge" "$UI_LOG" | grep -F -- "$1" | grep -F -- "$2" | tail -1 |
    sed -n 's/^Pick edge [^/]*\/\(.*\) at [0-9]*,[0-9]*$/\1/p'
}

# pick_box_edge side description: the box's top edge along `side`.
pick_box_edge() {
  local edge
  edge=$(edge_of "F3:$1" "F3:top")
  [ -n "$edge" ] || ui_fail "no pick place logged for the box's top edge along $1"
  ui_step "$2"                             ui_click_pick "$edge"
}

ui_start_display

# --- Boundary Surface's Network of edges
# network: Boundary Surface started with Type set to Network.
network() {
  ui_mark
  ui_step "boundary surface (search)"      ui_command "Boundary Surface"
  ui_expect_new "Panel Boundary Surface input mode at " "the panel laid out"
  ui_step "Type: Network"                  ui_choose_text "Panel Boundary Surface input mode" "Network"
  expect_row u shown "Curves One Way shown"
  expect_row v shown "Crossing Curves shown"
}

echo "=== Boundary Surface › Network of edges"
ui_start_app --open "$NET"
ui_step "fit (F6)"                         ui_key F6

echo "--- The rim of a surface: four open edges, two each way"
network
ui_step "Curves One Way"                   ui_click_logged "Panel Boundary Surface input u"
ui_step "the lower curved edge"            ui_click_pick ',-30],"opening"'
ui_step "the upper curved edge"            ui_click_pick ',30],"opening"'
ui_step "Crossing Curves"                  ui_click_logged "Panel Boundary Surface input v"
ui_step "the straight edge at x = 0"       ui_click_pick 'F2.b0/{"at":[0,'
ui_mark
ui_step "the straight edge at x = 40"      ui_click_pick 'F2.b0/{"at":[40,'
ui_expect_new "Preview Boundary Surface: ok" "the four open edges preview a surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added boundary surface through 2 by 2 curves" "the rim's surface added"
ui_expect_log "(F6.b0): volume 0.000 mm3" "the network's surface, a surface body"

echo "--- BoundarySurface1 reopened: both groups in their order"
ui_double_click_expect "Timeline BoundarySurface1" "Editing F6 with Boundary Surface" "BoundarySurface1 is edited"
expect_row u shown "Curves One Way shown for the loaded network"
ui_expect_new "Preview Boundary Surface: ok" "the loaded edges preview the surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F6" "BoundarySurface1 saved as it is"

echo "--- Open edges with a 3D sketch's line"
network
ui_step "Curves One Way"                   ui_click_logged "Panel Boundary Surface input u"
ui_step "the lower curved edge"            ui_click_pick ',-30],"opening"'
ui_step "3DSketch1's line"                 ui_click_logged "Sketch entity F4/c3"
ui_step "Crossing Curves"                  ui_click_logged "Panel Boundary Surface input v"
ui_step "the straight edge at x = 0"       ui_click_pick '{"at":[0,'
ui_mark
ui_step "the straight edge at x = 40"      ui_click_pick '{"at":[40,'
ui_expect_new "Preview Boundary Surface: ok" "open edges and a sketch line preview a surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added boundary surface through 2 by 2 curves" "the mixed network added"

echo "--- A box's named edges"
network
ui_step "Curves One Way"                   ui_click_logged "Panel Boundary Surface input u"
pick_box_edge side0 "the box's top edge along side0"
pick_box_edge side2 "the box's top edge along side2"
ui_step "Crossing Curves"                  ui_click_logged "Panel Boundary Surface input v"
pick_box_edge side1 "the box's top edge along side1"
ui_mark
ui_step "3DSketch2's line, far off"        ui_click_logged "Sketch entity F5/c3"
ui_expect_new "do not meet crossing curves" "the panel says that the curves do not meet"
ui_mark
# shellcheck disable=SC2046 # its place, not a double-click there
ui_apart $(ui_logged_at "Sketch entity F5/c3")
ui_step "3DSketch2's line taken out again" ui_click_logged "Sketch entity F5/c3"
ui_expect_new "Boundary Surface Crossing Curves: 1 " "side1's edge alone again"
ui_mark
pick_box_edge side3 "the box's top edge along side3"
ui_expect_new "Preview Boundary Surface: ok" "the box's top edges preview a surface"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added boundary surface through 2 by 2 curves" "the box's network added"

ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $NET" "saved"
# Each entry's kind: an open edge "open", a named edge "edge", a sketch
# curve "sketch"; the rim's curves one way by their height, in click order.
KINDS='[([("open" if "openings" in e else "edge" if "edges" in e else "sketch") for e in f["u"]], [("open" if "openings" in e else "edge" if "edges" in e else "sketch") for e in f["v"]]) for f in doc["features"] if f["type"] == "boundary_surface"]'
expect_file "$NET" "$KINDS" \
  "[(['open', 'open'], ['open', 'open']), (['open', 'sketch'], ['open', 'open']), (['edge', 'edge'], ['edge', 'edge'])]" \
  "one entry per click: open edges, a sketch line, named edges"
expect_file "$NET" \
  '[round(e["openings"][0]["at"][0][2]) for e in [f for f in doc["features"] if f["type"] == "boundary_surface"][0]["u"]]' \
  "[-30, 30]" "the rim's curves one way in click order, after the edit too"
expect_file "$NET" \
  '[round(e["openings"][0]["at"][0][0]) for e in [f for f in doc["features"] if f["type"] == "boundary_surface"][0]["v"]]' \
  "[0, 40]" "the rim's crossing curves in click order"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_crashed && ui_fail "the application crashed"
ui_stop_app
ui_finish "Boundary Surface networks of edges"
