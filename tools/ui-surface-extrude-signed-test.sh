#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/commands/CommandSupport.cpp core/model/src/features/extrude.rs
# Two-sided surface extrusions take signed distances (signed sides:
# mitcad#765), on a design mitcad-cli makes: a circle of diameter 10 in Top
# (F1), pushed as a surface two ways with "signed": true, side 1 10 and
# side 2 -4, and a second circle of diameter 10 beside it in a sketch of
# its own (F3, not used yet).
#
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
# Saved, the file holds "signed": true for both.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-extrude-signed-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-surface-extrude-signed.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE="$WORK/signed.mitcad"
SAVED="$WORK/signed-saved.mitcad"

cat > "$WORK/design.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
    "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "two_sides", "signed": true,
      "side1": {"type": "distance", "distance": 10},
      "side2": {"type": "distance", "distance": -4}},
    "operation": "new_body"}},
  {"expect": {"feature": "Extrude1", "status": "ok"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [30, 0], "diameter": 10}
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

wall "$FILE" F2.b0 188.50 "before the edit, the wall runs from 4 to 10 above the sketch (188.50 mm2)"
echo "ok   before the edit: the wall runs from 4 to 10 above the sketch"

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6

echo "--- Extrude1 edited to 12: its signed distances kept"
ui_mark
ui_step "edit Extrude1 (double-click)"     ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Editing F2 with Surface Extrude" "editing it with its own panel"
ui_step "distance 12"                      ui_type_in "Panel Surface Extrude input distance" "12"
ui_expect_new "Preview Surface Extrude: ok" "the edit previewed"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F2" "edited"

echo "--- a new Surface Extrude, Two Sides 10 and -4: signed"
ui_mark
ui_step "surface extrude (search)"         ui_command "Surface Extrude"
ui_expect_new "Preview Surface Extrude: ok" "the second circle's wall previewed"
ui_step "Two Sides"                        ui_choose_text "Panel Surface Extrude input direction" "Two Sides"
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
signed=$(grep -Eo '"signed" *: *true' "$SAVED" | wc -l)
[ "$signed" -ge 2 ] || ui_fail "both extrusions' signed distances are in the file (found $signed)"
echo "ok   the signed distances saved"

wall "$SAVED" F2.b0 251.33 "edited, the wall runs from 4 to 12 above the sketch (251.33 mm2), not 16 high"
echo "ok   after the edit: the wall runs from 4 to 12 above the sketch"
wall "$SAVED" F4.b0 188.50 "the new wall runs from 4 to 10 above the sketch (188.50 mm2), not 14 high"
echo "ok   the new two-sided extrusion: the wall runs from 4 to 10 above the sketch"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
ui_finish "UI surface extrude signed"
