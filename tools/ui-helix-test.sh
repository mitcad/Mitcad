#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands tools/cli
# check-all sources: core/model/src/features/helix.rs geometry/src/helix_brep.cpp
# The Helix command (mitcad#27) through the real UI: 2 mm squares turned
# about Z in one design, their volumes by Pappus' rule (the turns times
# 2 pi times the square's distance from the axis times its area):
#   - Helix3, made as the FreeCAD import writes a helix of a height and
#     turns (a pitch "h / t"), opens with them and takes other turns.
#   - Helix4, a new one, 3 turns of 10, edited to a height of 25 at pitch
#     5, left-handed, narrowing 2 a turn (mitcad#83: MitCad's
#     construction, so the square's mean distance from the axis counts),
#     opens again as that.
#   - Helix1, which the FreeCAD import made widening, keeps its
#     construction (`freecad`) when it is edited.
#   - Helix2, with flat ends (mitcad#1798: 2 turns, a flat start of 180
#     deg, transitions of 90 deg, no flat end), opens with them, keeps them
#     when its pitch is edited, and takes a flat end of 90 deg in the
#     panel: 3.25 turns' volume, saved in its `end`.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-helix-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-helix.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# expect_file 'python expression of doc' expected what: in the saved design.
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$WORK/helix.mitcad" "$1") || ui_fail "$3: cannot read helix.mitcad"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}
# save: the design saved, its line since then.
save() {
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $WORK/helix.mitcad" "saved"
}
# helix turns distance: the volume a 2 mm square turned about Z sweeps.
helix() { awk -v n="$1" -v r="$2" 'BEGIN { printf "%.6f", n * 2 * 3.14159265358979 * r * 4 }'; }

# Four 2 mm squares on XZ, turned about Z:
# - Sketch1 (F1), 51 mm from the axis: 3 turns of 5, widening 1 a turn,
#   the square following the Frenet frame of a spiral of the same pitch and
#   growth a hundred times as far from the axis (the construction
#   `freecad`, as the FreeCAD import writes it): Helix1 (F2).
# - Sketch2 (F3), 11 mm from the axis: 2 turns of 10 with flat ends
#   (mitcad#1798), a flat start of half a turn, a quarter turn of
#   transition at each end, no flat end: Helix2 (F4). The pitch keeps the
#   square's turns apart over the flat start.
# - Sketch3 (F5), 11 mm from the axis too: a helix of the parameters h (its
#   height) and t (its turns): Helix3 (F6).
# - Sketch4 (F7), 31 mm from the axis, last, so that a new helix takes it.
cat > "$WORK/helix.json" << EOF
[
  {"cmd": "add_parameter", "name": "h", "expression": "20 mm", "unit": "mm"},
  {"cmd": "add_parameter", "name": "t", "expression": "4", "unit": ""},
  {"cmd": "sketch.create", "plane": "xz"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [50, 0], "width": 2, "height": 2},
  {"cmd": "add_feature", "def": {"type": "helix", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "axis": "z", "pitch": 5, "revolutions": 3, "growth": 1, "construction": "freecad",
    "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": "xz"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 0], "width": 2, "height": 2},
  {"cmd": "add_feature", "def": {"type": "helix", "profiles": [{"sketch": "F3", "region": "$RECT"}],
    "axis": "z", "pitch": 10, "revolutions": 2,
    "start": {"transition_angle": "90 deg", "flat_angle": "180 deg"},
    "end": {"transition_angle": "90 deg", "flat_angle": "0 deg"}, "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": "xz"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [10, 0], "width": 2, "height": 2},
  {"cmd": "add_feature", "def": {"type": "helix", "profiles": [{"sketch": "F5", "region": "$RECT"}],
    "axis": "z", "pitch": "h / t", "revolutions": "t", "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": "xz"},
  {"cmd": "sketch.add_rectangle", "sketch": "F7", "corner": [-32, 0], "width": 2, "height": 2}
]
EOF
"$CLI" run "$WORK/helix.json" --save "$WORK/helix.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli helix"; }

ui_start_display
ui_start_app --open "$WORK/helix.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Timeline Helix3 at" "the helices on the timeline"

echo "--- Helix3, a height and turns of parameters: 2 turns"
ui_mark
ui_step "double-click Helix3"              ui_double_click_logged "Timeline Helix3"
ui_expect_new "Editing F6 with Helix" "editing Helix3"
ui_expect_new "Panel Helix choices: type=revolutions_and_height, hand=right" "the height and the turns"
ui_expect_new "Helix Height: h = 20 mm" "the height is h"
ui_expect_new "Helix Revolutions: t = 4" "the turns are t"
ui_step "2 turns"                          ui_type_in "Panel Helix input revolutions" "2"
ui_expect_new "Helix Revolutions: 2 = 2" "2 turns typed"
ui_expect_new "Preview Helix: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F6" "Helix3 edited"
ui_expect_volume "Body Body3 (F6.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(helix 2 11)" "two turns" 1e-5

echo "--- Helix4: the last square about Z, 3 turns of 10"
ui_mark
ui_step "helix (search)"                   ui_command "Helix"
ui_expect_new "Command Helix started" "helix started"
ui_expect_new "Panel Helix choices: type=revolutions_and_pitch, hand=right, operation=new_body" \
  "revolutions and pitch, right-handed, a new body"
ui_expect_new "Helix Profiles: 1 profile [profile $RECT of F7]" "the newest profile taken"
# The origin's axes in the view as its light bulb shows them (mitcad#1030).
ui_show_origin
ui_step "pick the Z axis"                  ui_click_logged "Datum z"
ui_expect_new "Helix Axis: 1 axis [axis z]" "Z picked"
ui_expect_new "Manipulator Helix pitch at" "the pitch has an arrow"
ui_expect_new "Preview Helix: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added helix (New Body), 3 turns of 10, right-handed" "helix added"
ui_expect_volume "New body Body4 (F8.b0): volume \([0-9.]*\) mm3" "$(helix 3 31)" "three turns" 1e-5

echo "--- Helix4 edited: 25 high at pitch 5, left-handed"
ui_expect_log "Timeline Helix4 at" "Helix4 on the timeline"
ui_mark
ui_step "double-click Helix4"              ui_double_click_logged "Timeline Helix4"
ui_expect_new "Editing F8 with Helix" "editing Helix4"
ui_step "Height and Pitch"                 ui_choose "Panel Helix input type" 1
ui_expect_new "Helix: Type = Height and Pitch" "height and pitch"
ui_expect_new "Panel Helix input height at" "the height shown"
ui_step "height 25"                        ui_type_in "Panel Helix input height" "25"
ui_step "pitch 5"                          ui_type_in "Panel Helix input pitch" "5"
ui_expect_new "Manipulator Helix height at" "the height has an arrow"
ui_step "Left Hand"                        ui_choose "Panel Helix input hand" 1
ui_expect_new "Helix: Handedness = Left Hand" "left-handed"
ui_step "growth -2"                        ui_type_in "Panel Helix input growth" "-2"
ui_expect_new "Helix Growth: -2 = -2 mm" "narrowing 2 a turn"
ui_expect_new "Preview Helix: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F8" "Helix4 edited"
# From 31 to 21 mm from the axis: a mean of 26.
ui_expect_volume "Body Body4 (F8.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(helix 5 26)" "five turns, narrowing" 1e-5

echo "--- Helix4 opens as it was made"
ui_mark
ui_step "double-click Helix4"              ui_double_click_logged "Timeline Helix4"
ui_expect_new "Panel Helix choices: type=height_and_pitch, hand=left, operation=new_body" \
  "height and pitch, left-handed"
ui_expect_new "Helix Height: 25 mm" "the height of 25"
ui_expect_new "Helix Pitch: 5 mm" "the pitch of 5"
ui_expect_new "Helix Growth: -2 mm" "the growth of -2"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Helix cancelled" "nothing changed"
save
expect_file '[f.get("construction") for f in doc["features"] if f["uid"] in ("F6", "F8")]' \
  "[None, 'mitcad']" "Helix4 is MitCad's growing helix"

echo "--- Helix1, of FreeCAD's construction, edited: 2 turns"
ui_mark
ui_step "double-click Helix1"              ui_double_click_logged "Timeline Helix1"
ui_expect_new "Editing F2 with Helix" "editing Helix1"
ui_expect_new "Helix Growth: 1 mm" "the growth of 1"
ui_step "2 turns"                          ui_type_in "Panel Helix input revolutions" "2"
ui_expect_new "Preview Helix: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F2" "Helix1 edited"
save
expect_file \
  '[([p["value"] for p in doc["parameters"] if p["name"] == f["revolutions"]], f.get("construction")) for f in doc["features"] if f["uid"] == "F2"]' \
  "[([2.0], 'freecad')]" "still FreeCAD's construction, 2 turns"

echo "--- Helix2, with flat ends (mitcad#1798): its pitch edited, the ends kept"
# The ends' angles of the saved Helix2, in the order flat start, start
# transition, end transition, flat end (the numbers of their expressions).
ENDS='[next(p["expression"].split()[0] for p in doc["parameters"] if p["name"] == f[s][k]) for f in doc["features"] if f["uid"] == "F4" for (s, k) in (("start", "flat_angle"), ("start", "transition_angle"), ("end", "transition_angle"), ("end", "flat_angle"))]'
ui_mark
ui_step "double-click Helix2"              ui_double_click_logged "Timeline Helix2"
ui_expect_new "Editing F4 with Helix" "editing Helix2"
ui_expect_new "Helix Flat Start: 180 deg" "its flat start"
ui_expect_new "Helix Start Transition: 90 deg" "its start's transition"
ui_expect_new "Helix End Transition: 90 deg" "its end's transition"
ui_expect_new "Helix Flat End: 0 deg" "no flat end"
ui_step "pitch 12"                         ui_type_in "Panel Helix input pitch" "12"
ui_expect_new "Helix Pitch: 12 = 12 mm" "the pitch typed"
ui_expect_new "Preview Helix: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F4" "Helix2 edited"
save
expect_file "$ENDS" "['180', '90', '90', '0']" "the flat ends kept"
expect_file '[[p["value"] for p in doc["parameters"] if p["name"] == f["pitch"]] for f in doc["features"] if f["uid"] == "F4"]' \
  "[[12.0]]" "the pitch of 12"

echo "--- A flat end of 90 deg set in the panel"
ui_mark
ui_step "double-click Helix2"              ui_double_click_logged "Timeline Helix2"
ui_expect_new "Editing F4 with Helix" "editing Helix2"
ui_expect_new "Helix Pitch: 12 mm" "the pitch of 12"
ui_expect_new "Helix Flat Start: 180 deg" "its flat start still"
ui_step "flat end 90"                      ui_type_in "Panel Helix input flat_end" "90"
ui_expect_new "Helix Flat End: 90 = 90 deg" "the flat end typed"
ui_expect_new "Preview Helix: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F4" "Helix2 edited"
ui_expect_new "Body Body2 (F4.b0): volume" "the helix measured"
# 2 turns and 180 + 90 + 90 + 90 deg of ends: 3.25 turns, whatever the
# pitch (the square stays in a plane through the axis).
ui_expect_volume "Body Body2 (F4.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$(helix 3.25 11)" \
  "3.25 turns with the ends" 1e-4
save
expect_file "$ENDS" "['180', '90', '90', '90']" "the flat end in the feature"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI helix test"
