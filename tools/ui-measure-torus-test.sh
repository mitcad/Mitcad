#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/Selection.cpp app/MainWindow.cpp
# check-all sources: core/model-api/src/analysis.rs tools/cli
# A toroidal face's ring in Measure and on the selection card (mitcad#3101,
# GitHub mitcad/Mitcad#1079), through the real UI, on an inch design
# mitcad-cli makes: a ring torus of 25 mm major radius and 5 mm tube radius
# (Body1, F1) and a cylinder 2 in across and 1 in high (Body2, F2) whose top
# rim is rounded with 0.25 in (F3: a quarter of a ring of 0.75 in major
# radius).
#   1. Measure, the torus picked: Inner diameter 1.5748 in (40 mm), Outer
#      diameter 2.3622 in (60 mm), Tube radius 0.1969 in (5 mm), its area
#      and axis as before; the log line in mm.
#   2. Measure, the rounding picked (a trimmed toroidal face): its whole
#      ring, Inner diameter 1 in, Outer diameter 2 in, Tube radius 0.25 in.
#   3. Measure, the cylinder's side: Diameter 2 in and Radius 1 in as
#      before, no ring.
#   4. The torus and the rounding selected with no command open: the card
#      shows the same values as Measure; Change Active Units to mm: 40 mm,
#      60 mm and 5 mm.
#   5. Measure in mm: Inner diameter 40 mm, Outer diameter 60 mm.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-torus-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-measure-torus.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/ring.mitcad
TORUS='face F1.b0/F1:side0'
ROUNDING='face F2.b0/F3:fillet('
SIDE='face F2.b0/F2:side0'

# JSON numbers are mm in every design (core/model-api/src/reference/core.md).
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "set_units", "length": "in"},
  {"cmd": "add_feature", "uid": "F1", "def": {"type": "torus", "plane": "xy", "center": [0, 0],
    "diameter": 50, "section_diameter": 10, "operation": "new_body"}},
  {"cmd": "add_feature", "uid": "F2", "def": {"type": "cylinder", "plane": "xy", "center": [80, 0],
    "diameter": 50.8, "height": 25.4, "operation": "new_body"}},
  {"cmd": "add_feature", "uid": "F3", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:side0|F2:top}"], "radius": 6.35}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# expect_measured "text" "description": the card's last logged measurements
# have the text (up to 6 s).
expect_measured() {
  local card=""
  for _ in $(seq 1 30); do
    card=$(grep -F "Idle card measurements: " "$UI_LOG" | tail -1)
    [[ $card == *"$1"* ]] && break
    sleep 0.2
  done
  [[ $card == *"$1"* ]] || ui_fail "$2: '$1' not on the card: $card"
  echo "ok   $2"
}

# measure_one "pick" "description": Measure opened, the pick taken (Measure
# logs where faces are picked), left open for the checks.
measure_one() {
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Command Measure started" "Measure started"
  ui_expect_new "Pick places:" "where the faces are picked"
  ui_step "pick $2"                        ui_click_pick "$1"
  ui_expect_new "Measure Selection 1: 1 face" "$2 picked"
}

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Timeline Torus1 at" "the timeline is logged"
ui_step "fit (F6)"                         ui_key F6

echo "--- 1. The torus in Measure, in inches"
measure_one "$TORUS" "the torus"
ui_expect_new "inner_diameter 40, outer_diameter 60, tube_radius 5, axis (0, 0, 0) along (0, 0, " \
  "the ring logged in mm, the axis as before"
ui_expect_new "Panel Measure result Selection 1: toroidal face: Inner diameter = 1.5748 in, Outer diameter = 2.3622 in, Tube radius = 0.1969 in, Area = " \
  "the inner and outer diameters and the tube radius in inches, the area after them"
grep -F "Panel Measure result Selection 1: toroidal face" "$UI_LOG" | tail -1 | grep -qF "Axis through = (" ||
  ui_fail "the torus has no axis row: $(grep -F "Panel Measure result Selection 1" "$UI_LOG" | tail -1)"
echo "ok   its axis as before"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Measure cancelled" "Measure cancelled"

echo "--- 2. The rounding: its whole ring"
measure_one "$ROUNDING" "the rounding"
ui_expect_new "inner_diameter 25.4, outer_diameter 50.8, tube_radius 6.35" "the ring logged in mm"
ui_expect_new "Panel Measure result Selection 1: toroidal face: Inner diameter = 1 in, Outer diameter = 2 in, Tube radius = 0.25 in" \
  "the whole ring of the rounding, its tube radius the rounding's"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Measure cancelled" "Measure cancelled"

echo "--- 3. The cylinder's side as before"
measure_one "$SIDE" "the cylinder's side"
ui_expect_new "Panel Measure result Selection 1: cylindrical face: Diameter = 2 in, Radius = 1 in, Area = " \
  "its diameter and radius"
grep -F "Panel Measure result Selection 1: cylindrical face" "$UI_LOG" | tail -1 | grep -qF "diameter =" &&
  ui_fail "the cylinder has a ring: $(grep -F "Panel Measure result Selection 1" "$UI_LOG" | tail -1)"
echo "ok   no ring on the cylinder"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Measure cancelled" "Measure cancelled"

echo "--- 4. The selection card, in inches then in mm"
ui_sync
ui_mark
ui_step "select the rounding"              ui_click_pick "$ROUNDING"
ui_expect_new "Selected: 1 face" "the rounding selected"
expect_measured "Inner diameter: 1 in | Outer diameter: 2 in | Tube radius: 0.25 in" \
  "the card shows the rounding's ring as Measure does"
ui_step "clear the selection (Esc)"        ui_key Escape
ui_sync
ui_mark
ui_step "select the torus"                 ui_click_pick "$TORUS"
ui_expect_new "Selected: 1 face" "the torus selected"
expect_measured "Inner diameter: 1.5748 in | Outer diameter: 2.3622 in | Tube radius: 0.19685 in" \
  "the card shows the torus's ring in inches"
ui_mark
ui_step "Change Active Units (search)"     ui_command "Change Active Units"
ui_expect_new "Units dialog opened: in (mm | cm | m | in | ft)" "the design is in inches"
ui_focus_dialog '^Units$'
ui_step "mm (Up Up Up)"                    ui_key Up Up Up
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Units: mm" "the design is in millimetres now"
expect_measured "Inner diameter: 40 mm | Outer diameter: 60 mm | Tube radius: 5 mm" \
  "the same pick shown anew in mm"
ui_step "clear the selection (Esc)"        ui_key Escape
ui_sync

echo "--- 5. Measure in mm"
measure_one "$TORUS" "the torus"
ui_expect_new "Panel Measure result Selection 1: toroidal face: Inner diameter = 40 mm, Outer diameter = 60 mm, Tube radius = 5 mm" \
  "Inner diameter 40 mm and Outer diameter 60 mm"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "measure closed"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI measure torus test"
