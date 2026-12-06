#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/GearCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/gear.rs core/model/src/features/gear_profile.rs geometry/src/gear.cpp
# check-all sources: core/model/src/features/gear_profile/cycloid.rs core/model/src/features/gear_profile/worm.rs
# check-all sources: core/model/src/features/gear_profile/crown.rs core/model/src/features/gear_profile/lantern.rs
# check-all sources: core/model/src/features/gear_profile/hypocycloid.rs core/model/src/features/gear_profile/spherical.rs
# check-all sources: app/commands/PlaceInputs.cpp core/model/src/features/seat.rs core/model-api/src/seats.rs tools/cli
# check-all sources: core/model/src/print_fits.rs core/model-api/src/gears.rs app/commands/DriveCommands.cpp core/model-api/src/drives.rs
# Gear (mitcad#472) through the real UI; the Windows counterpart is
# tools/ui-windows-gear-test.ps1 (ctest app.ui-windows-gear). The Backlash
# and the Bore Clearance start as the printed-fit parameters gear_backlash
# and shaft_bore_clearance (0.2 mm each, mitcad#623):
#   1. Gear in an empty design, placed by a click on the XY plane and both
#      distances 0 (it waits for a pick, mitcad#656): a spur gear of 20
#      teeth, module 2, 10 wide; its note shows the derived diameters (pitch
#      40, outside 44, root 35). OK makes Gear1 (F1.b0), its teeth
#      thinner by the backlash, and creates gear_backlash.
#   2. Gear again: Rack picked by its icon, Mesh With a face of Gear1 (the
#      mesh places a rack, no pick needed), 10 teeth, 12 high: the note shows its pitch line (20 pi = 62.8319 mm) and
#      the centre distance (20 mm); OK makes the rack below the gear
#      (F2.b0). Each type picked by its icon is checked taken ("Gear: Type
#      = Rack", mitcad#3329: the Type row laid out one line high once the
#      panel's message box appeared, Module lay over Rack's icon).
#   3. On a shaft (mitcad#578), in a design mitcad-cli makes (an 8 mm
#      cylinder 30 high, Cylinder1, F1.b0): Gear (Spur, 20 teeth) with
#      Place On the cylinder's top edge: the note shows the bore the shaft
#      gives with the printed fit (8.2 mm); an offset of 5 mm; OK makes the
#      gear on the shaft (F2.b0: Gear1's volume less the 8.2 mm bore
#      through its 10 mm) and creates shaft_bore_clearance.
#   4. Gear Pair (mitcad#656), in a design with two 8 mm shafts 60 mm
#      apart (Cylinder1 F1.b0 at the origin, Cylinder2 F2.b0 at (60, 0)):
#      the shafts' top edges picked as the two axes, ratio 2: the rows list
#      the gears that fit (module, teeth, the deviation only where the
#      ratio is not met, the fit), the exact pairs needing no correction
#      against undercut with the fewest teeth first (2 mm, 20 and 40
#      teeth: 2 x 60 / 2 = 60; 2.5 mm with 16 teeth, corrected, after
#      them); the second row (module 1.25, 32 and 64 teeth) previewed, as
#      new bodies; a Second Offset of 5 mm keeps the second row chosen
#      (mitcad#761); OK makes both gears.
#   5. Gear Pair with a shaft in another component's occurrence
#      (mitcad#754), in a design with an 8 mm shaft in Motor:1 (F1.b0, the
#      occurrence 60 mm along X) and one in the root at the origin
#      (F2.b0): the root's shaft first and the motor's second is refused
#      with the reason (the second gear meshes, so it goes on a shaft of
#      the active component); the motor's shaft first, as a seat with its
#      occurrence link, and the root's second list the gears for the axes
#      60 mm apart, and OK makes both gears there.
#   6. Cycloidal teeth (mitcad#2607), in an empty design: Cycloid picked in
#      the Type list, placed on XY: the note shows its diameters (pitch 40,
#      outside 44, root 35); OK makes Gear1 (Cycloid). Then Cycloid Rack
#      meshing it, 10 teeth, 12 high: the note shows its pitch line and the
#      centre distance (20 mm); OK makes the rack.
#   7. A worm (mitcad#2607), in an empty design: Worm picked in the Type
#      list, placed on XY, Make the Pair on: the note shows the pair's
#      ratio (20 teeth on one start); OK makes the worm and its wheel.
#   8. A crown gear (mitcad#2607), in an empty design: Crown picked in the
#      Type list, 40 teeth, its teeth 4 mm long, placed on XY, Make the Pair
#      on: the note shows the ratio to its pinion of 20 teeth (2); OK makes
#      the crown gear and its pinion.
#   9. A lantern gear and its driver (mitcad#2607), in an empty design:
#      Lantern picked in the Type list (10 pins of module 2), placed on XY:
#      the note shows its pin circle (pitch 20), its discs (outside 24 + pi)
#      and inside its pins (20 - pi); OK makes Gear1. Then Lantern Driver,
#      30 teeth, placed on XY 40 mm along X and meshing with a pin of
#      Gear1: the note shows the centre distance (40 mm) and the contact
#      ratio; OK makes the driver.
#  10. A hypocycloid disc (mitcad#2607), in an empty design: Hypocycloid
#      Disc picked in the Type list (11 lobes of module 2), placed on XY,
#      Make the Pair on: the note shows its pin circle (24), the pin ring
#      0.7 mm off its centre and the drive's ratio (11); OK makes the disc
#      and its pin ring. Then a disc without its pair 100 mm along X, and a
#      Lantern gear of 12 pins meshing with it (the mesh places it): the
#      note shows the centre distance (0.7 mm) and the ratio; OK makes it.
#  11. A spiral bevel pair (mitcad#2607), in an empty design: Spiral Bevel
#      picked in the Type list (20 teeth and a mate of 20, module 2, 10
#      wide, the spiral 35 degrees), Left-Handed on, placed on XY: the note
#      shows its pitch angle (45 degrees) and the pair's ratio (1); OK makes
#      the gear and its mate of the other hand.
#  12. A worm and its throated wheel (mitcad#2607), in an empty design:
#      Worm picked in the Type list, Make the Pair on, Throated on, placed
#      on XY: the note shows the pair's ratio (20 teeth on one start); OK
#      makes the worm and the wheel that wraps round it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-gear-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-gear.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/shaft.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
    "diameter": 8, "height": 30, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/shaft.json" --save "$WORK/shaft.mitcad" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
cat > "$WORK/shafts.json" << 'JSON'
[
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
    "diameter": 8, "height": 30, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [60, 0],
    "diameter": 8, "height": 30, "operation": "new_body"}}
]
JSON
cat > "$WORK/motor.json" << 'JSON'
[
  {"cmd": "create_component", "name": "Motor", "transform": {"translation": [60, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
    "diameter": 8, "height": 30, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
    "diameter": 8, "height": 30, "operation": "new_body"}}
]
JSON
"$CLI" run "$WORK/motor.json" --save "$WORK/motor.mitcad" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
"$CLI" run "$WORK/shafts.json" --save "$WORK/shafts.mitcad" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app

echo "--- 1. A spur gear on XY"
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Gear Backlash: gear_backlash = 0.2 mm" "the backlash is the printed-fit parameter" 30
ui_place_on_xy Gear
ui_expect_new "Panel Gear note: Pitch diameter 40 mm, outside 44 mm, root 35 mm" "the derived diameters shown"
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Spur), 20 teeth, module 2" "the gear added" 30
ui_expect_new "Created user parameter gear_backlash = 0.2 mm" "gear_backlash created with the gear" 30
ui_expect_volume 'New body [^ ]* (F1\.b0): volume \([0-9.]*\) mm3' 12283.094 "Gear1" 1e-5

echo "--- 2. A rack meshing it"
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Rack"                             ui_click_logged "Panel Gear input kind=rack"
ui_expect_new "Gear: Type = Rack" "Rack taken: its icon reached, not covered by the fields under the Type row"
ui_step "teeth 10"                       ui_type_in "Panel Gear input teeth" "10"
ui_step "height 12"                        ui_type_in "Panel Gear input height" "12"
ui_mark
ui_step "Mesh With"                        ui_click_logged "Panel Gear input mesh_with"
ui_expect_new "Pick places:" "the picks are logged"
ui_expect_new "Pick face F1.b0/F1:" "a face of Gear1 can be picked"
face=$(sed -n 's/^Pick face F1\.b0\/\(F1:[a-z_]*([0-9]*)\) at [0-9]*,[0-9]*$/\1/p' "$UI_LOG" | tail -1)
[ -n "$face" ] || ui_fail "no face of Gear1 to pick"
ui_mark
ui_step "click $face"                      ui_click_pick "face F1.b0/$face at"
ui_expect_new "Panel Gear note: Pitch line 62.8319 mm, center distance 20 mm" \
  "the rack's pitch line and centre distance shown" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Rack), 10 teeth, module 2" "the rack added" 30
ui_expect_volume 'New body [^ ]* (F2\.b0): volume \([0-9.]*\) mm3' 6173.320 "the rack" 1e-5
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 3. A spur gear on a shaft (mitcad#578)"
ui_stop_app
ui_start_app --open "$WORK/shaft.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0" "the shaft shown"
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_expect_new "Gear Bore Clearance: shaft_bore_clearance = 0.2 mm" "the bore clearance is the printed-fit parameter"
ui_step "teeth 20"                         ui_type_in "Panel Gear input teeth" "20"
ui_mark
ui_step "Place On"                         ui_click_logged "Panel Gear input at"
ui_expect_new "Pick places:" "the picks are logged"
ui_expect_new "Pick edge F1.b0/E{F1:side0|F1:top} at" "the shaft's top edge can be picked"
ui_mark
ui_step "click the shaft's top edge"       ui_click_pick "edge F1.b0/E{F1:side0|F1:top} at"
ui_expect_new "Place Gear: axis edge E{F1:side0|F1:top} of F1.b0" "placed on the shaft's end"
ui_expect_new "bore 8.2 mm (shaft 8 mm)" "the bore the shaft gives, with the printed fit" 30
ui_mark
ui_step "More"                             ui_click_logged "Panel Gear input at_more"
ui_step "offset 5"                         ui_type_in "Panel Gear input at_offset" "5"
ui_expect_new "Preview Gear: ok" "5 mm down the shaft previewed" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Spur), 20 teeth, module 2" "the gear on the shaft added" 30
ui_expect_new "Created user parameter shaft_bore_clearance = 0.2 mm" "shaft_bore_clearance created with the gear" 30
ui_expect_volume 'New body [^ ]* (F2\.b0): volume \([0-9.]*\) mm3' 11754.992 "the gear with the shaft's bore" 1e-5
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 4. Gear Pair between two shafts (mitcad#656)"
ui_stop_app
ui_start_app --open "$WORK/shafts.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0, F2.b0" "the shafts shown"
ui_mark
ui_step "Gear Pair"                        ui_command "Gear Pair"
ui_expect_new "Command Gear Pair started" "the panel opened" 30
ui_expect_new "Pick edge F1.b0/E{F1:side0|F1:top} at" "the first shaft's top edge can be picked"
ui_mark
ui_step "the first shaft"                  ui_click_pick "edge F1.b0/E{F1:side0|F1:top} at"
ui_expect_new "Gear Pair First Axis: 1 edge" "the first axis picked"
ui_expect_new "Pick edge F2.b0/E{F2:side0|F2:top} at" "the second shaft's top edge can be picked"
ui_mark
ui_step "the second shaft"                 ui_click_pick "edge F2.b0/E{F2:side0|F2:top} at"
ui_expect_new "Gear Pair candidates: " "the model's candidates" 30
ui_expect_new "center distance 60 mm" "the axes 60 mm apart"
ui_expect_new "Panel Gear Pair options candidate: 2 mm, 20:40" "no correction and the fewest teeth first" 30
ui_mark
ui_step "operation: New Body"              ui_choose "Panel Gear Pair input operation" 1
ui_expect_new "Preview Gear Pair: ok" "the pair previewed" 30
ui_mark
ui_step "the second row"                   ui_click_logged "Panel Gear Pair input candidate=1"
ui_expect_new "Gear Pair: Gears = 1.25 mm" "module 1.25 chosen"
ui_expect_new "Preview Gear Pair: ok" "module 1.25 previewed" 30
# An Offset asks for the candidates again: the second row stays chosen
# (mitcad#761).
ui_mark
ui_step "More"                             ui_click_logged "Panel Gear Pair input drive_more"
ui_expect_new "Panel Gear Pair input second_offset at" "the Second Offset shown"
ui_sync
ui_mark
ui_step "Second Offset 5"                  ui_type_in "Panel Gear Pair input second_offset" "5"
ui_expect_new "Gear Pair candidates: " "the candidates again for the offset" 30
ui_expect_new "Gear Pair candidate kept: row 2" "the second row still chosen"
ui_expect_new "Preview Gear Pair: ok" "the offset previewed" 30
[ -n "$SHOT" ] && ui_capture "${SHOT%.png}-pair.png"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear pair, module 1.25, 32 and 64 teeth (exact)" "both gears added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 5. Gear Pair with a shaft in another component's occurrence (mitcad#754)"
ui_stop_app
ui_start_app --open "$WORK/motor.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Body F1.b0 in O1 at " "the motor's shaft shown in its occurrence"
ui_mark
ui_step "Gear Pair"                        ui_command "Gear Pair"
ui_expect_new "Command Gear Pair started" "the panel opened" 30
ui_expect_new "Pick edge F2.b0/E{F2:side0|F2:top} at" "the root's shaft top edge can be picked"
ui_mark
ui_step "the root's shaft first"           ui_click_pick "edge F2.b0/E{F2:side0|F2:top} at"
ui_expect_new "Gear Pair First Axis: 1 edge" "the first axis picked"
ui_expect_new "Pick edge F1.b0/E{F1:side0|F1:top} at" "the motor's shaft top edge can be picked"
ui_mark
ui_step "the motor's shaft second"         ui_click_pick "edge F1.b0/E{F1:side0|F1:top} at"
ui_expect_new "Gear Pair candidates: none: The second gear meshes with the first" \
  "a meshing gear on another component's shaft refused with the reason" 30
ui_step "Cancel (Escape)"                  ui_key Escape
ui_sync
ui_mark
ui_step "Gear Pair"                        ui_command "Gear Pair"
ui_expect_new "Command Gear Pair started" "the panel opened again" 30
ui_expect_new "Pick edge F1.b0/E{F1:side0|F1:top} at" "the motor's shaft top edge can be picked"
ui_mark
ui_step "the motor's shaft first"          ui_click_pick "edge F1.b0/E{F1:side0|F1:top} at"
ui_expect_new "Gear Pair First Axis: 1 edge" "the first axis picked"
ui_expect_new "Pick edge F2.b0/E{F2:side0|F2:top} at" "the root's shaft top edge can be picked"
ui_mark
ui_step "the root's shaft second"          ui_click_pick "edge F2.b0/E{F2:side0|F2:top} at"
ui_expect_new "Gear Pair candidates: " "the model's candidates" 30
ui_expect_new "center distance 60 mm" "the axes 60 mm apart, where the occurrence puts the shaft"
ui_mark
ui_step "operation: New Body"              ui_choose "Panel Gear Pair input operation" 1
ui_expect_new "Preview Gear Pair: ok" "the pair previewed" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear pair, module " "both gears added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 6. Cycloidal teeth (mitcad#2607): a gear and a rack meshing it"
ui_stop_app
ui_start_app
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Cycloid"                          ui_click_logged "Panel Gear input kind=cycloid"
ui_expect_new "Gear: Type = Cycloid" "Cycloid taken"
ui_place_on_xy Gear
ui_expect_new "Panel Gear note: Pitch diameter 40 mm, outside 44 mm, root 35 mm" "the cycloid gear's diameters shown"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Cycloid), 20 teeth, module 2" "the cycloid gear added" 30
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Cycloid Rack"                     ui_click_logged "Panel Gear input kind=cycloid_rack"
ui_expect_new "Gear: Type = Cycloid Rack" "Cycloid Rack taken"
ui_step "teeth 10"                        ui_type_in "Panel Gear input teeth" "10"
ui_step "height 12"                        ui_type_in "Panel Gear input height" "12"
ui_mark
ui_step "Mesh With"                        ui_click_logged "Panel Gear input mesh_with"
ui_expect_new "Pick places:" "the picks are logged"
ui_expect_new "Pick face F1.b0/F1:" "a face of the cycloid gear can be picked"
face=$(sed -n 's/^Pick face F1\.b0\/\(F1:[a-z_]*([0-9]*)\) at [0-9]*,[0-9]*$/\1/p' "$UI_LOG" | tail -1)
[ -n "$face" ] || ui_fail "no face of the cycloid gear to pick"
ui_mark
ui_step "click $face"                      ui_click_pick "face F1.b0/$face at"
ui_expect_new "Panel Gear note: Pitch line 62.8319 mm, center distance 20 mm" \
  "the cycloid rack's pitch line and centre distance shown" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Cycloid Rack), 10 teeth, module 2" "the cycloid rack added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 7. A worm and its wheel (mitcad#2607)"
ui_stop_app
ui_start_app
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Worm"                             ui_click_logged "Panel Gear input kind=worm"
ui_expect_new "Gear: Type = Worm" "Worm taken"
ui_place_on_xy Gear
ui_expect_new "ratio 20" "the worm and its wheel of 20 teeth shown with their ratio" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Worm), 1 starts, module 2" "the worm and its wheel added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 8. A crown gear and its pinion (mitcad#2607)"
ui_stop_app
ui_start_app
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Crown"                            ui_click_logged "Panel Gear input kind=crown"
ui_expect_new "Gear: Type = Crown" "Crown taken"
ui_step "teeth 40"                         ui_type_in "Panel Gear input teeth" "40"
ui_step "face width 4"                     ui_type_in "Panel Gear input face_width" "4"
ui_place_on_xy Gear
ui_expect_new "ratio 2" "the crown gear and its pinion of 20 teeth shown with their ratio" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Crown), 40 teeth, module 2" "the crown gear and its pinion added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 9. A lantern gear and its driver (mitcad#2607)"
ui_stop_app
ui_start_app
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Lantern"                          ui_click_logged "Panel Gear input kind=lantern"
ui_expect_new "Gear: Type = Lantern" "Lantern taken"
ui_place_on_xy Gear
ui_expect_new "Panel Gear note: Pitch diameter 20 mm, outside 27.1416 mm, inside 16.8584 mm" \
  "the lantern gear's pin circle, discs and inside shown" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Lantern), 10 pins, module 2" "the lantern gear added" 30
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Lantern Driver"                   ui_click_logged "Panel Gear input kind=lantern_driver"
ui_expect_new "Gear: Type = Lantern Driver" "Lantern Driver taken"
ui_step "teeth 30"                         ui_type_in "Panel Gear input teeth" "30"
ui_place_on_xy Gear
ui_mark
ui_step "Distance 1: 40"                   ui_type_in "Panel Gear input at_offset1" "40"
ui_expect_new "Gear Distance 1: 40 = 40 mm" "Distance 1 typed" 30
ui_mark
ui_step "Mesh With"                        ui_click_logged "Panel Gear input mesh_with"
ui_expect_new "Pick places:" "the picks are logged"
ui_expect_new "Pick face F1.b0/F1:" "a face of the lantern gear can be picked"
face=$(sed -n 's/^Pick face F1\.b0\/\(F1:[a-z_]*([0-9]*)\) at [0-9]*,[0-9]*$/\1/p' "$UI_LOG" | tail -1)
[ -n "$face" ] || ui_fail "no pin of the lantern gear to pick"
ui_mark
ui_step "click $face"                      ui_click_pick "face F1.b0/$face at"
ui_expect_new "center distance 40 mm, ratio 0.3333, contact ratio " \
  "the driver's centre distance, ratio and contact ratio shown" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Lantern Driver), 30 teeth, module 2" "the driver added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 10. A hypocycloid disc and its pin rings (mitcad#2607)"
ui_stop_app
ui_start_app
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Hypocycloid Disc"                 ui_click_logged "Panel Gear input kind=hypocycloid_disc"
ui_expect_new "Gear: Type = Hypocycloid Disc" "Hypocycloid Disc taken"
ui_place_on_xy Gear
ui_expect_new "center distance 0.7 mm, ratio 11" \
  "the disc's pin ring 0.7 mm off its centre and the drive's ratio shown" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | grep -q "^Panel Gear note: Pin circle 24 mm, outside " ||
  ui_fail "the disc's pin circle not shown"
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Hypocycloid Disc), 11 lobes, module 2" "the disc and its pin ring added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Hypocycloid Disc"                 ui_click_logged "Panel Gear input kind=hypocycloid_disc"
ui_expect_new "Gear: Type = Hypocycloid Disc" "Hypocycloid Disc taken"
ui_mark
ui_step "Make the Pair off"                ui_click_logged "Panel Gear input pair"
ui_expect_new "Gear: Make the Pair = off" "the disc alone"
ui_place_on_xy Gear
ui_mark
ui_step "Distance 1: 100"                  ui_type_in "Panel Gear input at_offset1" "100"
ui_expect_new "Gear Distance 1: 100 = 100 mm" "Distance 1 typed" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Hypocycloid Disc), 11 lobes, module 2" "the disc alone added" 30
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Lantern"                          ui_click_logged "Panel Gear input kind=lantern"
ui_expect_new "Gear: Type = Lantern" "Lantern taken"
ui_step "pins 12"                          ui_type_in "Panel Gear input pins" "12"
ui_mark
ui_step "Mesh With"                        ui_click_logged "Panel Gear input mesh_with"
ui_expect_new "Pick places:" "the picks are logged"
ui_expect_new "Pick face F2.b0/F2:" "a face of the second disc can be picked"
face=$(sed -n 's/^Pick face F2\.b0\/\(F2:[a-z_]*([0-9]*)\) at [0-9]*,[0-9]*$/\1/p' "$UI_LOG" | tail -1)
[ -n "$face" ] || ui_fail "no lobe of the disc to pick"
ui_mark
ui_step "click $face"                      ui_click_pick "face F2.b0/$face at"
ui_expect_new "center distance 0.7 mm, ratio 11" "the lantern gear's centre 0.7 mm off the disc's, the ratio shown" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Lantern), 12 pins, module 2" "the lantern gear around the disc added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 11. A spiral bevel pair (mitcad#2607)"
ui_stop_app
ui_start_app
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Spiral Bevel"                     ui_click_logged "Panel Gear input kind=spiral_bevel"
ui_expect_new "Gear: Type = Spiral Bevel" "Spiral Bevel taken"
ui_mark
ui_step "Left-Handed on"                   ui_click_logged "Panel Gear input left_handed"
ui_expect_new "Gear: Left-Handed = on" "a left-hand spiral"
ui_place_on_xy Gear
ui_expect_new "pitch angle 45°, ratio 1" "the pair's pitch angle and ratio shown" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Spiral Bevel), 20 teeth, module 2" "the spiral bevel gear and its mate added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 12. A worm and its throated wheel (mitcad#2607)"
ui_stop_app
ui_start_app
ui_mark
ui_step "Gear"                             ui_command "Gear"
ui_expect_new "Command Gear started" "the panel opened, waiting for a pick" 30
ui_mark
ui_step "Worm"                             ui_click_logged "Panel Gear input kind=worm"
ui_expect_new "Gear: Type = Worm" "Worm taken"
ui_mark
ui_step "Throated on"                      ui_click_logged "Panel Gear input throated"
ui_expect_new "Gear: Throated = on" "the wheel the pair makes throated"
ui_place_on_xy Gear
ui_expect_new "ratio 20" "the worm and its throated wheel of 20 teeth shown with their ratio" 30
grep "^Panel Gear note: " "$UI_LOG" | tail -1 | sed 's/^/     /'
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added gear (Worm), 1 starts, module 2" "the worm and its throated wheel added" 30
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI gear test"
