#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/extrude.rs core/model/src/features/path.rs tools/cli
# Editing a surface extrusion of curves run as drawn keeps them so
# (mitcad#3572, follow-up of mitcad#3448), on a design mitcad-cli makes as
# the FreeCAD import makes it: two lines in Top, c1 (0, 0) to (10, 0) and
# c4 on from its end to (10, -10) (a sketch numbers its curves and points
# together), bending to the right, pushed 10 along their own direction
# (0, 3, 4) as a surface:
#   - Extrude1 with `curves_as_drawn` (the chain runs from c1 to c4),
#   - Extrude2 without it, the reference (the chain runs from c4 to c1, so
#     that it bends to the left): its walls face the other way.
# c1's wall lies in a plane whose normal is (0, -4, 3) or (0, 4, -3) as it
# faces (along the sketch normal instead it would be (0, 1, 0) or (0, -1,
# 0)); its area is 10 x 10 = 100 mm2. Extrude1 is edited in the Surface
# Extrude panel (distance 12, OK): it keeps its direction and its curves as
# drawn (the panel shows neither); saved, the file holds the curves as
# drawn, and its c1 wall is 120 mm2 along the direction, facing as before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-extrude-as-drawn-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-surface-extrude-as-drawn.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE="$WORK/as-drawn.mitcad"
SAVED="$WORK/as-drawn-saved.mitcad"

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
  {"expect": {"feature": "Extrude2", "status": "ok"}}
]
EOF
"$CLI" run "$WORK/design.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli design"; }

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

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
ui_finish "UI surface extrude as drawn"
