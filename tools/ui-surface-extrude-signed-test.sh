#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/commands/CommandSupport.cpp core/model/src/features/extrude.rs
# check-all sources: core/model/src/features/path.rs tools/cli
# Surface extrusions keep in an edit what their panel does not show, on one
# design mitcad-cli makes.
#
# Curves run as drawn (mitcad#3572, follow-up of mitcad#3448), as the
# FreeCAD import makes them: two lines in Top (F1), c1 (0, 0) to (10, 0)
# and c4 on from its end to (10, -10) (a sketch numbers its curves and
# points together), bending to the right, pushed 10 along their own
# direction (0, 3, 4) as a surface:
#   - Extrude1 (F2) with `curves_as_drawn` (the chain runs from c1 to c4),
#   - Extrude2 (F3) without it, the reference (the chain runs from c4 to
#     c1, so that it bends to the left): its walls face the other way.
# c1's wall lies in a plane whose normal is (0, -4, 3) or (0, 4, -3) as it
# faces (along the sketch normal instead it would be (0, 1, 0) or (0, -1,
# 0)); its area is 10 x 10 = 100 mm2. Extrude1 is edited in the Surface
# Extrude panel (distance 12, OK): it keeps its direction and its curves as
# drawn (the panel shows neither); saved, the file holds the curves as
# drawn, and its c1 wall is 120 mm2 along the direction, facing as before.
#
# Two-sided surface extrusions take signed distances (signed sides:
# mitcad#765): beside the lines a circle of diameter 10 in Top (F4), pushed
# as a surface two ways with "signed": true, side 1 10 and side 2 -4
# (Extrude3, F5), and a second circle of diameter 10 in a sketch of its own
# (F6, the last, not used yet).
#   - Edited (mitcad#3592, follow-up of mitcad#3572): side 2 ends on
#     side 1's side, so the wall runs from 4 to 10 above the sketch: 6 high,
#     pi x 10 x 6 = 188.50 mm2 (without the flag each side would go its own
#     way by its size, 14 high, 439.82 mm2). The extrusion is edited in the
#     Surface Extrude panel (distance 12, OK): it stays signed (the panel
#     does not show the flag); the wall runs from 4 to 12, 8 high,
#     251.33 mm2 (without the flag 16 high, 502.65 mm2).
#   - New (mitcad#3614): a new Surface Extrude takes the second circle by
#     itself, Two Sides, Distance 10 and Distance 2 -4 (OK): it is written
#     signed, as the solid Extrude's panel writes it, and its wall runs from
#     4 to 10 above the sketch (188.50 mm2), not refused for the negative
#     distance and not 14 high.
#
# Saved, the file holds "signed": true for both. One start makes the two
# edits and the new extrusion, and one save holds them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-extrude-signed-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-surface-extrude-signed.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE="$WORK/signed.mitcad"
SAVED="$WORK/signed-saved.mitcad"

cat > "$WORK/design.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [10, 0]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": "p3", "end": [10, -10]},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
    "curves": {"sketch": "F1", "curves": ["c1", "c4"]}, "curves_as_drawn": true,
    "extent": {"type": "distance", "distance": 10}, "direction": [0, 3, 4], "operation": "new_body"}},
  {"expect": {"feature": "Extrude1", "status": "ok"}},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
    "curves": {"sketch": "F1", "curves": ["c1", "c4"]},
    "extent": {"type": "distance", "distance": 10}, "direction": [0, 3, 4], "operation": "new_body"}},
  {"expect": {"feature": "Extrude2", "status": "ok"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F4", "center": [40, 0], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
    "profiles": [{"sketch": "F4", "region": "r{c1}"}],
    "extent": {"type": "two_sides", "signed": true,
      "side1": {"type": "distance", "distance": 10},
      "side2": {"type": "distance", "distance": -4}},
    "operation": "new_body"}},
  {"expect": {"feature": "Extrude3", "status": "ok"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F6", "center": [70, 0], "diameter": 10}
]
EOF
"$CLI" run "$WORK/design.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli design"; }

# wall file body area what: the body has one face of that area (mm2).
wall() {
  printf '[{"expect": {"query": {"query": "faces", "body": "%s", "min_area": %s, "max_area": %s}, "result": {"total": 1}}}]\n' \
    "$2" "$(awk -v a="$3" 'BEGIN { print a - 0.05 }')" "$(awk -v a="$3" 'BEGIN { print a + 0.05 }')" \
    > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$1" > "$WORK/check.log" 2>&1 || {
    cat "$WORK/check.log"
    ui_fail "$4"
  }
}

# has file body normal area: whether the body has one planar face of that
# outward normal and area (mm2).
has() {
  printf '[{"expect": {"query": {"query": "faces", "body": "%s", "normal": %s, "normal_tolerance": 1e-4, "min_area": %s, "max_area": %s}, "result": {"total": 1}}}]\n' \
    "$2" "$3" "$(awk -v a="$4" 'BEGIN { print a - 0.01 }')" "$(awk -v a="$4" 'BEGIN { print a + 0.01 }')" \
    > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$1" > "$WORK/check.log" 2>&1
}

# facing file body area: FACING is "up" when c1's wall faces (0, -4, 3),
# "down" when it faces (0, 4, -3); fails when it is neither or both.
facing() {
  local up=0 down=0
  has "$1" "$2" "[0, -4, 3]" "$3" && up=1
  has "$1" "$2" "[0, 4, -3]" "$3" && down=1
  if [ "$up$down" = 10 ]; then
    FACING=up
  elif [ "$up$down" = 01 ]; then
    FACING=down
  else
    cat "$WORK/check.log"
    ui_fail "$2: c1's wall of $3 mm2 along the direction (0, 3, 4), facing one way"
  fi
}

facing "$FILE" F2.b0 100
drawn=$FACING
facing "$FILE" F3.b0 100
reference=$FACING
[ "$drawn" != "$reference" ] || ui_fail "the walls of the curves as drawn face the other way than the reference's"
echo "ok   before the edit: Extrude1's c1 wall faces $drawn, the reference's $reference"

wall "$FILE" F5.b0 188.50 "before the edit, the wall runs from 4 to 10 above the sketch (188.50 mm2)"
echo "ok   before the edit: the wall runs from 4 to 10 above the sketch"

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6

echo "--- Extrude1 edited to 12: its direction and its curves as drawn kept"
ui_mark
ui_step "edit Extrude1 (double-click)"     ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Editing F2 with Surface Extrude" "editing it with its own panel"
ui_expect_new 'Surface Extrude: keeps {"curves_as_drawn":true,"direction":[0,3,4]}' "its direction and curves as drawn kept"
ui_step "distance 12"                      ui_type_in "Panel Surface Extrude input distance" "12"
ui_expect_new "Preview Surface Extrude: ok" "the edit previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F2" "edited"

echo "--- Extrude3 edited to 12: its signed distances kept"
ui_mark
ui_step "edit Extrude3 (double-click)"     ui_double_click_logged "Timeline Extrude3"
ui_expect_new "Editing F5 with Surface Extrude" "editing it with its own panel"
ui_step "distance 12"                      ui_type_in "Panel Surface Extrude input distance" "12"
ui_expect_new "Preview Surface Extrude: ok" "the edit previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F5" "edited"

echo "--- a new Surface Extrude, Two Sides 10 and -4: signed"
ui_mark
ui_step "surface extrude (search)"         ui_command "Surface Extrude"
ui_expect_new "Preview Surface Extrude: not built: Type a distance or drag the arrow." "zero waits for a distance"
ui_mark
ui_step "Two Sides"                        ui_choose_text "Panel Surface Extrude input direction" "Two Sides"
ui_expect_new "Preview Surface Extrude: not built: Type a distance or drag the arrow." "both sides at zero wait, no overlap"
ui_step "distance 10"                      ui_type_in "Panel Surface Extrude input distance" "10"
ui_mark
ui_step "distance 2: -4"                   ui_type_in "Panel Surface Extrude input distance2" "-4"
ui_expect_new "Preview Surface Extrude: ok" "a negative Distance 2 previewed (signed)"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added surface extrude of 1 profiles and 0 curves" "the new wall added"

ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
cp "$FILE" "$SAVED"
grep -Eq '"curves_as_drawn" *: *true' "$SAVED" || ui_fail "the extrusion's curves as drawn are in the file"
echo "ok   the curves as drawn saved"

facing "$SAVED" F2.b0 120
edited=$FACING
[ "$edited" = "$drawn" ] || ui_fail "edited, Extrude1's c1 wall faces $edited, before $drawn"
echo "ok   after the edit: Extrude1's c1 wall 120 mm2 along the direction, facing $edited as before"

signed=$(grep -Eo '"signed" *: *true' "$SAVED" | wc -l)
[ "$signed" -ge 2 ] || ui_fail "both extrusions' signed distances are in the file (found $signed)"
echo "ok   the signed distances saved"

wall "$SAVED" F5.b0 251.33 "edited, the wall runs from 4 to 12 above the sketch (251.33 mm2), not 16 high"
echo "ok   after the edit: the wall runs from 4 to 12 above the sketch"
wall "$SAVED" F7.b0 188.50 "the new wall runs from 4 to 10 above the sketch (188.50 mm2), not 14 high"
echo "ok   the new two-sided extrusion: the wall runs from 4 to 10 above the sketch"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
ui_finish "UI surface extrude as drawn and signed"
