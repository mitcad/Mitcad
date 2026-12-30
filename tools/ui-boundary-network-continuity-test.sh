#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp core/model/src/features/boundary_surface.rs
# check-all sources: geometry/src/surface_fills.cpp core/cpp/bridge/surface_fills.cpp tools/cli
# Boundary Surface's Network meeting faces along its outer curves
# (mitcad#4571, GitHub mitcad/Mitcad#1516), through the real UI
# (core/model-api/src/reference/sweeps-surfaces.md, "A network meeting faces along its outer
# curves"):
#   - Two walls 10 high, surfaces: Extrude1 (F2) of a quarter arc, Extrude2
#     (F4) of a line; BlendCurve1 (F5) and BlendCurve2 (F6) arch from the
#     tops of the first wall's side edges to the second's, Curvature at both
#     ends. BoundarySurface1 (F7), made by the script: the blends one way,
#     the walls' top edges crossing them, each G1. BlendCurve3 (F8) and
#     BlendCurve4 (F9) likewise from the bottoms of the side edges, hanging
#     below. BoundarySurface2 (F10): these blends one way, Sketch1's arc and
#     Sketch2's line crossing them, each G1 to its wall's face (to_face).
#   - BoundarySurface1 edited: the panel opens with both edges in Crossing
#     Curves and an Own Continuity row for each; the preview runs through
#     the curves. The first row set to G2, OK and saved: the definition
#     keeps the first edge at G2 and the second at G1, still in Crossing
#     Curves.
#   - BoundarySurface2 edited: two rows, each with its wall's face; OK and
#     saved, the faces to meet are kept.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-boundary-network-continuity-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-boundary-network-continuity.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
FILE=$WORK/strip.mitcad

cat > "$WORK/strip.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
    {"id": "p1", "type": "point", "at": [0, 0], "fixed": true},
    {"id": "p2", "type": "point", "at": [20, 0], "fixed": true},
    {"id": "p3", "type": "point", "at": [0, 20], "fixed": true},
    {"id": "c4", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}]}},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true, "operation": "new_body",
    "curves": {"sketch": "F1", "curves": ["c4"]}, "extent": {"type": "distance", "distance": 10}}},
  {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
    {"id": "p1", "type": "point", "at": [100, 0], "fixed": true},
    {"id": "p2", "type": "point", "at": [80, 20], "fixed": true},
    {"id": "c4", "type": "line", "start": "p1", "end": "p2"}]}},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true, "operation": "new_body",
    "curves": {"sketch": "F3", "curves": ["c4"]}, "extent": {"type": "distance", "distance": 10}}},
  {"cmd": "add_feature", "def": {"type": "blend_curve",
    "first": {"curve": {"body": "F2.b0", "free_edges": {"opening": {"faces": ["F2:side(c4)"]}, "at": [[20, 0, 5]]}},
      "end": "end", "continuity": "curvature"},
    "second": {"curve": {"body": "F4.b0", "free_edges": {"opening": {"faces": ["F4:side(c4)"]}, "at": [[100, 0, 5]]}},
      "end": "end", "continuity": "curvature"}}},
  {"cmd": "add_feature", "def": {"type": "blend_curve",
    "first": {"curve": {"body": "F2.b0", "free_edges": {"opening": {"faces": ["F2:side(c4)"]}, "at": [[0, 20, 5]]}},
      "end": "end", "continuity": "curvature"},
    "second": {"curve": {"body": "F4.b0", "free_edges": {"opening": {"faces": ["F4:side(c4)"]}, "at": [[80, 20, 5]]}},
      "end": "end", "continuity": "curvature"}}},
  {"cmd": "add_feature", "def": {"type": "boundary_surface",
    "u": [{"feature": "F5"}, {"feature": "F6"}],
    "v": [{"body": "F2.b0", "openings": [{"opening": {"faces": ["F2:side(c4)"]}, "at": [[14.142135623730951, 14.142135623730951, 10]]}], "continuity": "g1"},
          {"body": "F4.b0", "openings": [{"opening": {"faces": ["F4:side(c4)"]}, "at": [[90, 10, 10]]}], "continuity": "g1"}]}},
  {"cmd": "add_feature", "def": {"type": "blend_curve",
    "first": {"curve": {"body": "F2.b0", "free_edges": {"opening": {"faces": ["F2:side(c4)"]}, "at": [[20, 0, 5]]}},
      "end": "start", "continuity": "curvature"},
    "second": {"curve": {"body": "F4.b0", "free_edges": {"opening": {"faces": ["F4:side(c4)"]}, "at": [[100, 0, 5]]}},
      "end": "start", "continuity": "curvature"}}},
  {"cmd": "add_feature", "def": {"type": "blend_curve",
    "first": {"curve": {"body": "F2.b0", "free_edges": {"opening": {"faces": ["F2:side(c4)"]}, "at": [[0, 20, 5]]}},
      "end": "start", "continuity": "curvature"},
    "second": {"curve": {"body": "F4.b0", "free_edges": {"opening": {"faces": ["F4:side(c4)"]}, "at": [[80, 20, 5]]}},
      "end": "start", "continuity": "curvature"}}},
  {"cmd": "add_feature", "def": {"type": "boundary_surface",
    "u": [{"feature": "F8"}, {"feature": "F9"}],
    "v": [{"sketch": "F1", "curves": ["c4"], "continuity": "g1", "to_face": {"body": "F2.b0", "face": "F2:side(c4)"}},
          {"sketch": "F3", "curves": ["c4"], "continuity": "g1", "to_face": {"body": "F4.b0", "face": "F4:side(c4)"}}]}},
  {"expect": {"feature": "BoundarySurface1", "status": "ok"}},
  {"expect": {"feature": "BoundarySurface2", "status": "ok"}}
]
EOF
"$CLI" run "$WORK/strip.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli strip"; }

# expect_file file 'python expression of doc' expected what
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}

# Each network's crossing curves: their kind and continuity, a face to meet.
CROSSING='[[("body" in e, e.get("continuity", "g0"), e.get("to_face", {}).get("body")) for e in f["v"]] for f in doc["features"] if f["type"] == "boundary_surface"]'
expect_file "$FILE" "$CROSSING" \
  "[[(True, 'g1', None), (True, 'g1', None)], [(False, 'g1', 'F2.b0'), (False, 'g1', 'F4.b0')]]" \
  "the script's networks, each crossing curve G1"

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
grep -q "Recompute failed" "$UI_LOG" && ui_fail "the script's boundary surfaces did not compute"

echo "--- BoundarySurface1 edited: a row for each edge"
ui_mark
ui_double_click_expect "Timeline BoundarySurface1" "Editing F7 with Boundary Surface" "BoundarySurface1 is edited"
ui_expect_new "Panel Boundary Surface input curve_continuity.0.continuity at" "the first edge has a row"
ui_expect_new "Panel Boundary Surface input curve_continuity.1.continuity at" "the second edge has a row"
ui_expect_new "Preview Boundary Surface: ok" "the loaded network meets the walls"
ui_mark
ui_step "the first row's continuity G2"    ui_choose "Panel Boundary Surface input curve_continuity.0.continuity" 1
ui_expect_new "Preview Boundary Surface: ok" "the network meets the first wall with G2"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F7" "BoundarySurface1 saved"

echo "--- BoundarySurface2 edited: a row for each sketch curve, with its face"
ui_mark
ui_double_click_expect "Timeline BoundarySurface2" "Editing F10 with Boundary Surface" "BoundarySurface2 is edited"
ui_expect_new "Panel Boundary Surface input curve_continuity.1.continuity at" "each sketch curve has a row"
ui_expect_new "Preview Boundary Surface: ok" "the loaded network meets the picked faces"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F10" "BoundarySurface2 saved"
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file "$FILE" "$CROSSING" \
  "[[(True, 'g2', None), (True, 'g1', None)], [(False, 'g1', 'F2.b0'), (False, 'g1', 'F4.b0')]]" \
  "the first edge at G2, the rest as they were"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_crashed && ui_fail "the application crashed"
ui_finish "boundary surface network meeting faces"
