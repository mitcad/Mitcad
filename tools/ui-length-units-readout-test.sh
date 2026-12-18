#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/Selection.cpp app/framework/Selection.hpp
# check-all sources: app/framework/LengthUnits.cpp app/framework/LengthUnits.hpp
# check-all sources: app/view/ViewController.cpp app/framework/AppSettings.cpp tools/cli
# Lengths in the chosen unit (mitcad#2787, GitHub mitcad/Mitcad#860),
# through the real UI, on a design mitcad-cli makes: inches, a cylinder of
# radius 1 in (25.4 mm) and height 1 in.
#   1. Its top rim selected with no command open: the selection card says
#      Length 6.28319 in (about 6.283 in, Measure's 6.2832 in), Radius 1 in,
#      Diameter 2 in, no mm. Change Active Units to mm with the rim still
#      selected: the card shows the same pick anew in mm (159.593 mm,
#      25.4 mm, 50.8 mm).
#   2. The same in the Docked layout's info panel (--chrome=docked).
#   3. Preferences > General: Import tolerance in the unit of Default units
#      for new designs. 0.010 mm by default; in chosen, 0.000394 in; 0.001
#      in typed and OK is 0.0254 mm in the settings (what the .f3d import
#      takes). Reopened in in: 0.001000 in; mm chosen and OK: 0.025 mm
#      shown, the setting still 0.0254 mm; reopened and in chosen: 0.001000
#      in again (a rounded 0.025 mm would be 0.000984 in).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-length-units-readout-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-length-units-readout.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/inch.mitcad
SETTINGS=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
RIM='edge F2.b0/E{F2:end(r{c1})|'

# JSON numbers are mm in every design (core/model-api/src/reference/core.md).
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "set_units", "length": "in"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 50.8},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 25.4}, "operation": "new_body"}}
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

# select_rim layout: the rim measured once (Measure logs where the edges
# are picked; an idle view logs none), Measure cancelled, then the rim
# selected with no command open.
select_rim() {
  ui_step "fit (F6)"                       ui_key F6
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Command Measure started" "$1: Measure started"
  ui_expect_new "Pick places:" "$1: where the edges are picked"
  ui_step "pick the top rim"               ui_click_pick "$RIM"
  ui_expect_new "radius 25.4, diameter 50.8" "$1: Measure measures the rim"
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Measure cancelled" "$1: Measure cancelled"
  ui_sync
  ui_mark
  ui_step "select the top rim"             ui_click_pick "$RIM"
  ui_expect_new "Selected: 1 edge" "$1: the rim selected"
}

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Timeline Sketch1 at" "the timeline is logged"

echo "--- 1. The selection card in inches, then in mm"
select_rim "Floating"
expect_measured "Length: 6.28319 in | Radius: 1 in | Diameter: 2 in" "the card measures the rim in inches"
grep -F "Idle card measurements: " "$UI_LOG" | tail -1 | grep -qF " mm" &&
  ui_fail "the card still shows mm: $(grep -F "Idle card measurements: " "$UI_LOG" | tail -1)"
echo "ok   no mm on the card"
ui_mark
ui_step "Change Active Units (search)"     ui_command "Change Active Units"
ui_expect_new "Units dialog opened: in (mm | cm | m | in | ft)" "the design is in inches"
ui_focus_dialog '^Units$'
ui_step "mm (Up Up Up)"                    ui_key Up Up Up
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Units: mm" "the design is in millimetres now"
expect_measured "Length: 159.593 mm | Radius: 25.4 mm | Diameter: 50.8 mm" "the same pick shown anew in mm"

echo "--- 2. The Docked layout's info panel"
ui_stop_app
ui_start_app --open "$FILE" --chrome=docked
ui_expect_log "Timeline Sketch1 at" "the timeline is logged"
select_rim "Docked"
expect_measured "Length: 6.28319 in | Radius: 1 in | Diameter: 2 in" "the info panel measures the rim in inches"

echo "--- 3. Import tolerance in the unit of new designs"
# open_general: Preferences > General with Default units for new designs
# focused (Alt+U).
open_general() {
  ui_mark
  ui_step "Preferences: General (search)"  ui_command "Preferences: General"
  ui_focus_dialog '^Preferences$'
  ui_step "Default units for new designs (Alt+U)" ui_key alt+u
}
open_general
ui_expect_new "Preferences import tolerance shown: 0.010 mm" "0.01 mm by default, in mm"
ui_mark
ui_step "in (Down Down Down)"              ui_key Down Down Down
ui_expect_new "Preferences import tolerance shown: 0.000394 in" "0.01 mm is 0.000394 in"
ui_step "the tolerance (Shift+Tab)"        ui_key shift+Tab
ui_step "0.001 in"                         eval 'ui_key ctrl+a; xdotool type --delay 40 0.001'
ui_sync
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Preferences: import tolerance 0.0254 mm" "0.001 in typed is 0.0254 mm"
ui_expect_new "Preferences: default units for new designs in" "new designs are in inches"
grep -q "^geometricTolerance=0.0254\$" "$SETTINGS" ||
  ui_fail "the import tolerance setting is not 0.0254 mm: $(grep geometricTolerance "$SETTINGS")"
echo "ok   the setting the .f3d import reads is 0.0254 mm"

open_general
ui_expect_new "Preferences import tolerance shown: 0.001000 in" "reopened: 0.001 in"
ui_mark
ui_step "mm (Up Up Up)"                    ui_key Up Up Up
ui_expect_new "Preferences import tolerance shown: 0.025 mm" "in mm at the field's precision"
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Preferences: default units for new designs mm" "new designs are in mm again"
grep -q "^geometricTolerance=0.0254\$" "$SETTINGS" ||
  ui_fail "the unit change rounded the tolerance: $(grep geometricTolerance "$SETTINGS")"
echo "ok   the unit change keeps 0.0254 mm"
open_general
ui_expect_new "Preferences import tolerance shown: 0.025 mm" "reopened in mm"
ui_mark
ui_step "in (Down Down Down)"              ui_key Down Down Down
ui_expect_new "Preferences import tolerance shown: 0.001000 in" "still 0.001 in, not a rounded 0.025 mm"
ui_step "keep it (Esc)"                    ui_key Escape
ui_focus_main

ui_finish "UI length units readout test"
