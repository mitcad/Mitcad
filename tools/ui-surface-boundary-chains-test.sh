#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp core/model/src/features/boundary_surface.rs
# check-all sources: geometry/src/surface_fills.cpp core/cpp/bridge/surface_fills.cpp tools/cli
# check-all sources: app/framework/InputPicks.cpp app/framework/Theme.cpp tools/ui-scripts/surface-boundary-chains-hover.mitcad-ui
# Boundary Surface's Fill a Loop over the edges of two surface bodies, each
# chain with its own continuity (mitcad#4146, GitHub mitcad/Mitcad#1393),
# through the real UI (core/model-api/src/reference/sweeps-surfaces.md, "A loop over the
# edges of several bodies"):
#   - Low (F1) and High (F4, on a plane 15 up) each hold the line c3 from
#     (0, 0) to (20, 0), extruded 5 as surfaces: the walls F2.b0 (z 0 to
#     5) and F5.b0 (z 15 to 20) in y = 0. Sides (F6, on XZ) holds the
#     lines c5 and c6 from the low wall's top corners to the high wall's
#     bottom ones.
#   - BoundarySurface1 (F7), made by the script: the high wall's bottom
#     edge (G0), Sides' lines and the low wall's top edge (G1), each wall's
#     edge a single free edge.
#   - BoundarySurface1 edited: the panel opens with both walls' edges in
#     Boundary Edges, Edge Continuity G0 and one Own Continuity row, the low
#     wall's chain at G1; the preview fills. The row set to G2, OK and saved:
#     the definition keeps the high wall's entry at G0 and the low wall's
#     at G2.
#   - The saved design opened again with the driver's steps
#     (tools/ui-scripts/surface-boundary-chains-hover.mitcad-ui,
#     mitcad#4636, GitHub mitcad/Mitcad#1520): the pointer over the row's
#     Chain field draws the low wall's chain in the row's colour over
#     Boundary Edges' purple, the whole chain when the row's pick is the
#     wall's bottom edge; leaving the field, purple again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-boundary-chains-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-surface-boundary-chains.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
FILE=$WORK/walls.mitcad

# Sides on XZ: its x along the design's X, its y along -Z.
cat > "$WORK/walls.json" << 'EOF'
[
  {"cmd": "add_feature", "name": "Low", "def": {"type": "sketch", "plane": "xy", "entities": [
    {"id": "p1", "type": "point", "at": [0, 0]},
    {"id": "p2", "type": "point", "at": [20, 0]},
    {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true, "operation": "new_body",
   "curves": {"sketch": "F1", "curves": ["c3"]}, "extent": {"type": "distance", "distance": 5}}},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 15}}},
  {"cmd": "add_feature", "name": "High", "def": {"type": "sketch", "plane": "F3", "entities": [
    {"id": "p1", "type": "point", "at": [0, 0]},
    {"id": "p2", "type": "point", "at": [20, 0]},
    {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true, "operation": "new_body",
   "curves": {"sketch": "F4", "curves": ["c3"]}, "extent": {"type": "distance", "distance": 5}}},
  {"cmd": "add_feature", "name": "Sides", "def": {"type": "sketch", "plane": "xz", "entities": [
    {"id": "p1", "type": "point", "at": [0, -5]},
    {"id": "p2", "type": "point", "at": [0, -15]},
    {"id": "p3", "type": "point", "at": [20, -15]},
    {"id": "p4", "type": "point", "at": [20, -5]},
    {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
    {"id": "c6", "type": "line", "start": "p3", "end": "p4"}]}},
  {"cmd": "add_feature", "def": {"type": "boundary_surface", "boundary": [
    {"body": "F5.b0", "openings": [{"opening": {"faces": ["F5:side(c3)"]}, "at": [[10, 0, 15]]}]},
    {"sketch": "F6", "curves": ["c5", "c6"]},
    {"body": "F2.b0", "openings": [{"opening": {"faces": ["F2:side(c3)"]}, "at": [[10, 0, 5]]}],
     "continuity": "g1"}]}}
]
EOF
"$CLI" run "$WORK/walls.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli walls"; }

# expect_file file 'python expression of doc' expected what
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}

# The walls' entries of the loop and their continuities.
CHAINS='[(e["body"], e.get("continuity", "g0")) for f in doc["features"] if f["type"] == "boundary_surface" for e in f["boundary"] if "body" in e]'
expect_file "$FILE" "$CHAINS" "[('F5.b0', 'g0'), ('F2.b0', 'g1')]" "the script's chains, each with its continuity"

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
grep -q "Recompute failed" "$UI_LOG" && ui_fail "the script's boundary surface did not compute"

echo "--- BoundarySurface1 edited: a row for the low wall's chain"
ui_mark
ui_double_click_expect "Timeline BoundarySurface1" "Editing F7 with Boundary Surface" "BoundarySurface1 is edited"
ui_expect_new "Panel Boundary Surface input own_continuity.0.continuity at" "the low wall's chain has a row of its own"
grep -q "Panel Boundary Surface input own_continuity.1.continuity at" "$UI_LOG" &&
  ui_fail "the high wall's chain, at Edge Continuity, has a row too"
ui_expect_new "Preview Boundary Surface: ok" "the loaded chains fill the loop"
ui_mark
ui_step "the row's continuity G2"          ui_choose "Panel Boundary Surface input own_continuity.0.continuity" 1
ui_expect_new "Preview Boundary Surface: ok" "the loop fills with the low wall's chain at G2"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F7" "BoundarySurface1 saved"
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file "$FILE" "$CHAINS" "[('F5.b0', 'g0'), ('F2.b0', 'g2')]" "the low wall's chain at G2, the high wall's at G0"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_crashed && ui_fail "the application crashed"
ui_stop_app

echo "--- the pointer over the row's Chain field draws its chain in the row's colour (mitcad#4636)"
export MITCAD_TEST_WORK=$WORK MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$ROOT/tools/ui-scripts/surface-boundary-chains-hover.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$FILE"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the chain field hover's driver timed out"
wait "$UI_RUNNER" || { tail -n 80 "$UI_LOG" >&2; ui_fail "the chain field hover's steps failed"; }
UI_RUNNER=""
unset MITCAD_TEST_INPUT
ui_expect_log "Boundary Surface field own_continuity.0.chain highlighted in #886345: " \
  "the row's Chain field under the pointer draws its chain brown"
ui_expect_log "Boundary Surface field highlighted: none" "leaving the field returns the chain to purple"
ui_expect_log "TestDriver: done" "the chain field hover's steps passed"
ui_finish "surface boundary over the edges of two bodies"
