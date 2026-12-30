# SPDX-License-Identifier: MIT
# Input-driven Windows UI test for the build VM, the workflow's third part
# (tools/ui-windows-workflow-test.ps1 has the first): commands on designs
# mitcad-cli makes.
#  12. Helix and Hole (mitcad#27) on a design mitcad-cli makes: Helix (a
#      shortcut of the test's) turns a 2 mm square about the Z axis (a
#      click on it), 3 turns of a typed pitch, of the volume by Pappus'
#      rule; a counterdrilled, tapered hole as the FreeCAD import writes
#      one opens from the timeline (a double-click), and a typed taper keeps
#      its counterdrill; edited to a Clearance hole for M6 (mitcad#903) the
#      size fills its diameter and counterdrill, and a typed depth stays
#      when the size changes; a typed Countersink Diameter is marked and
#      its Reset to size makes it follow the size again (mitcad#980); then
#      edited to a hex press fit for a 5 mm pin at the printed fit
#      press_fit_interference (mitcad#1517).
#  13. Joints (mitcad#55) on a design mitcad-cli makes: a pin on a revolute
#      joint dragged in the view turns about its joint (one undo step); Joint
#      (J) puts a cap's top face onto a plate's, flipped, the preview showing
#      the cap where it goes.
#  14. Extrude's profile clicks (mitcad#199) in a sketch of a placed
#      component: a click on the newest profile takes it out instead of
#      listing it twice; clicks on nested squares' regions toggle them, and
#      the bodies have the odd/even area that is left.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-workflow-features-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-workflow-features'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-workflow-lib.ps1')

Own-Projects
Write-Host '--- Helix and a counterdrilled, tapered hole (mitcad#27)'
# The design: a 60 x 40 x 20 block (Sketch1 F1, Extrude1 F2); a hole at a
# 6.6 mm circle's centre (Plane1 F3 on the top face's plane, Sketch2 F4),
# counterdrilled 11 mm 3 deep at 90 degrees, tapered 2 degrees, through all,
# as the FreeCAD import writes one (Hole1 F5); a 2 mm square on XZ 11 mm
# from the Z axis (Sketch3 F6), the newest profile.
$cli = Find-Cli
$drilledScript = Join-Path $work 'drilled.json'
$drilled = Join-Path $work 'drilled.mitcad'
Set-Content -Encoding ascii $drilledScript (@'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 20}}},
  {"cmd": "sketch.create", "plane": "F3"},
  {"cmd": "sketch.add_circle", "sketch": "F4", "center": [30, 20], "diameter": 6.6},
  {"cmd": "add_feature", "def": {"type": "hole", "placement": {"type": "sketch_points", "sketch": "F4", "points": ["c1"]},
    "diameter": 6.6, "kind": {"type": "counterdrill", "diameter": 11, "depth": 3, "angle": 1.5707963267948966},
    "taper": 0.03490658503988659, "flat": true, "extent": {"type": "through_all"}, "flip": false,
    "participants": ["F2.b0"]}},
  {"cmd": "sketch.create", "plane": "xz"},
  {"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [10, 0], "width": 2, "height": 2}
]
'@ -creplace 'RECT', 'r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}')
$made = & $cli run $drilledScript --save $drilled
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $drilled)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }
Ui-StartApp 'mitcad27' @('--open', $drilled)
Ui-ExpectLog "Opened $workLogged/drilled.mitcad" 'the design opened'
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-Mark
Ui-Step 'helix (Shift+F7)'               { Ui-Key 'shift+F7' }
Ui-ExpectNew 'Command Helix started' 'Helix started'
Ui-ExpectNew 'Helix Profiles: 1 profile [profile r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]} of F6]' 'the square taken'
# The origin's axes in the view as its light bulb shows them (mitcad#1030).
Ui-ShowOrigin
# By its Browser row: a block's edge covers the axis in the view, and is picked there (mitcad#7716).
Ui-PickOriginRow 'Z'
Ui-ExpectNew 'Helix Axis: 1 axis [axis z]' 'Z picked'
Ui-Step 'pitch 5'                        { Ui-TypeIn 'Panel Helix input pitch' '5' }
Ui-ExpectNew 'Helix Pitch: 5 = 5 mm' 'the pitch typed'
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added helix (New Body), 3 turns of 5, right-handed' 'the helix added' 30
Ui-ExpectVolume 'New body \S+ \(F7\.b0\): volume ([0-9.]+) mm3' (3 * 2 * [Math]::PI * 11 * 4) 'three turns of the square' 1e-5
Ui-Mark
Ui-Step 'edit Hole1 (double-click)'      { Ui-DoubleClickLogged 'Timeline Hole1' }
Ui-ExpectNew 'Editing F5 with Hole' 'the hole opens for editing' 30
Ui-ExpectNew 'type=counterdrill, tap=simple, drill=flat' 'a counterdrill with a flat bottom'
Ui-ExpectNew 'Hole Taper Angle: 2 deg' 'its taper'
Ui-Step 'taper 1 degree'                 { Ui-TypeIn 'Panel Hole input taper' '1' }
Ui-ExpectNew 'Hole Taper Angle: 1 = 1 deg' 'the taper typed'
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Edited F5' 'the hole edited' 30
# The block less the hole: an 11 mm cylinder 3 deep, a 90 degree cone down
# to the wall leaning in by 1 degree from 3.3 mm, the wall to the bottom.
$lean = [Math]::Tan([Math]::PI / 180)
$cone = (5.5 - 3.3 + 3) / (1 - $lean)
$rc = 3.3 - $cone * $lean
$rb = 3.3 - 20 * $lean
$hole = [Math]::PI * (5.5 * 5.5 * 3 + ($cone - 3) / 3 * (5.5 * 5.5 + 5.5 * $rc + $rc * $rc) +
  (20 - $cone) / 3 * ($rc * $rc + $rc * $rb + $rb * $rb))
Ui-ExpectVolume 'Body \S+ \(F2\.b0\): volume [0-9.]+ -> ([0-9.]+) mm3' (48000 - $hole) 'still counterdrilled, tapered 1 degree'
# A Clearance hole for M6 (mitcad#903): Hole Tap Type Clearance fills the
# hole (ISO 273 Normal: 6.6) and its counterdrill (the ISO 4762 head's
# counterbore: 11, 6.4 deep, 90 degrees); a typed depth of 8 stays while
# the size goes to M8 and back.
Ui-Mark
Ui-Step 'edit Hole1 again (double-click)' { Ui-DoubleClickLogged 'Timeline Hole1' }
Ui-ExpectNew 'Editing F5 with Hole' 'the hole opens again' 30
Ui-Step 'taper 0'                        { Ui-TypeIn 'Panel Hole input taper' '0' }
Ui-ExpectNew 'Hole Taper Angle: 0 = 0 deg' 'no taper'
foreach ($tap in 'Tapped', 'Clearance') {
  Ui-Step "$tap (wheel)"                 { Ui-WheelLogged 'Panel Hole input tap' -1 }
  Ui-ExpectNew "Hole: Hole Tap Type = $tap" "Hole Tap Type $tap"
}
Ui-ExpectNew 'Hole sizes for M6 normal: diameter 6.6 mm, cb_diameter 11 mm, cb_depth 6.4 mm' 'M6 Normal fills 6.6, 11 and 6.4'
Ui-ExpectNew 'cd_diameter 11 mm, cd_depth 6.4 mm' 'the counterdrill as the counterbore'
Ui-Step 'counterdrill 8 deep'            { Ui-TypeIn 'Panel Hole input cd_depth' '8' }
Ui-ExpectNew 'Hole cd_depth typed: kept when the size changes' 'the typed depth is kept'
Ui-Mark
Ui-Step 'Screw Size M8 (wheel)'          { Ui-WheelLogged 'Panel Hole input clearance_size' -1 }
Ui-ExpectNew 'Hole: Screw Size = M8' 'M8 chosen'
Ui-ExpectNew 'Hole sizes for M8 normal: diameter 9 mm, cb_diameter 15 mm' 'M8 fills 9 and 15'
Ui-ExpectNew '; kept cd_depth' 'the typed depth stays at M8'
Ui-Mark
Ui-Step 'Screw Size M6 (wheel)'          { Ui-WheelLogged 'Panel Hole input clearance_size' 1 }
Ui-ExpectNew 'Hole sizes for M6 normal: diameter 6.6 mm, cb_diameter 11 mm' 'back to 6.6 and 11'
Ui-ExpectNew '; kept cd_depth' 'the typed depth stays at M6'
# A typed Countersink Diameter no longer follows the size (mitcad#980): it
# is marked in its field, and the mark's Reset to size makes it follow
# again; back to the counterdrill for the volume.
Ui-Mark
Ui-Step 'Countersink (wheel)'            { Ui-WheelLogged 'Panel Hole input type' 1 }
Ui-ExpectNew 'Hole: Hole Type = Countersink' 'countersink chosen'
Ui-Step 'countersink 17'                 { Ui-TypeIn 'Panel Hole input cs_diameter' '17' }
Ui-ExpectNew 'Hole cs_diameter typed: kept when the size changes' 'the typed countersink is kept'
Ui-ExpectNew 'Panel Hole cs_diameter mark: Typed: does not follow the size' 'and marked'
Ui-ExpectNew 'Panel Hole mark cs_diameter at ' 'its mark is in the field'
Ui-Mark
Ui-Step 'Screw Size M8 (wheel)'          { Ui-WheelLogged 'Panel Hole input clearance_size' -1 }
Ui-ExpectNew '; kept cs_diameter, cd_depth' 'the typed countersink stays at M8'
Ui-Mark
Ui-Step 'Reset to size'                  { Ui-ClickLogged 'Panel Hole mark cs_diameter' }
Ui-ExpectNew 'Hole cs_diameter reset: follows the size' 'Reset to size'
Ui-ExpectNew 'cs_diameter 17.92 mm' 'the countersink follows M8 again'
Ui-ExpectNew 'Panel Hole cs_diameter mark cleared' 'no longer marked'
Ui-Mark
Ui-Step 'Screw Size M6 (wheel)'          { Ui-WheelLogged 'Panel Hole input clearance_size' 1 }
Ui-ExpectNew 'cs_diameter 13.44 mm' 'and M6'
Ui-Step 'Counterdrill (wheel)'           { Ui-WheelLogged 'Panel Hole input type' -1 }
Ui-ExpectNew 'Hole: Hole Type = Counterdrill' 'the counterdrill again'
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Edited F5' 'the hole edited to a clearance hole' 30
# The block less an 11 mm cylinder 8 deep, the 90 degree cone down to the
# 6.6 mm wall (2.2 high), the wall to the bottom.
$hole = [Math]::PI * (5.5 * 5.5 * 8 + 2.2 / 3 * (5.5 * 5.5 + 5.5 * 3.3 + 3.3 * 3.3) + 3.3 * 3.3 * (20 - 8 - 2.2))
Ui-ExpectVolume 'Body \S+ \(F2\.b0\): volume [0-9.]+ -> ([0-9.]+) mm3' (48000 - $hole) 'an M6 clearance hole, counterdrilled 8 deep'
# A hex press fit for a 5 mm pin (mitcad#1517): Hole Tap Type Press Fit
# (after Clearance), its interference the printed fit
# press_fit_interference (0.1 mm), created with the hole; the block less a
# hex whose flats are 4.9 mm apart, through its 20 mm
# (tools/cli/tests/press_fit_holes.json).
Ui-Mark
Ui-Step 'edit Hole1 a third time (double-click)' { Ui-DoubleClickLogged 'Timeline Hole1' }
Ui-ExpectNew 'Editing F5 with Hole' 'the hole opens a third time' 30
Ui-Step 'Press Fit (wheel)'              { Ui-WheelLogged 'Panel Hole input tap' -1 }
Ui-ExpectNew 'Hole: Hole Tap Type = Press Fit' 'Hole Tap Type Press Fit'
# Press Fit offers the printed fit in Interference (typed, the name would
# open the field's suggestions, whose Enter creates a parameter).
Ui-ExpectNew 'Hole interference: the printed fit press_fit_interference' 'the printed fit offered'
Ui-ExpectNew 'Hole Interference: press_fit_interference = 0.1 mm' 'the interference is the printed-fit parameter'
Ui-Step 'diameter 5'                     { Ui-TypeIn 'Panel Hole input diameter' '5' }
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Edited F5' 'the hole edited to a hex press fit' 30
Ui-ExpectNew 'Created user parameter press_fit_interference = 0.1 mm' 'press_fit_interference created with the hole' 30
Ui-ExpectVolume 'Body \S+ \(F2\.b0\): volume [0-9.]+ -> ([0-9.]+) mm3' (48000 - [Math]::Sqrt(3) / 2 * 4.9 * 4.9 * 20) 'a hex press fit'

Write-Host '--- Joints (mitcad#55): a drag in the view, a joint from its panel'
# The design: Plate:1 (a 40 x 40 x 10 block, grounded), Pin:1 (10 x 10 x 20)
# on a revolute joint on the plate's top at rest 30 degrees (Joint1 F7),
# Cap:1 (10 x 10 x 5) at y = 100.
$jointsScript = Join-Path $work 'joints.json'
$joints = Join-Path $work 'joints.mitcad'
Set-Content -Encoding ascii $jointsScript (@'
[
  {"cmd": "create_component", "name": "Plate"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Pin", "transform": {"translation": [100, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Cap", "transform": {"translation": [0, 100, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Plate:1"},
  {"cmd": "add_joint", "kind": "revolute", "flip": true,
    "a": {"occurrence": "Pin:1", "geometry": {"body": "F4.b0", "face": "F4:end(RECT)"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"}},
    "limits": {"rz": {"min": "-90 deg", "max": "90 deg", "rest": "30 deg"}}}
]
'@ -creplace 'RECT', 'r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}')
$made = & $cli run $jointsScript --save $joints
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $joints)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }
Ui-StartApp 'joints' @('--open', $joints)
Ui-ExpectLog "Opened $workLogged/joints.mitcad" 'the design opened'
Ui-ExpectLog 'Browser joints: Joint1 placed' 'the browser lists the joint'
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-ExpectLog 'Body F4.b0 in O2 at' 'the pin is shown'
Ui-Mark
$pin = Ui-LoggedAt 'Body F4.b0 in O2'
Ui-Step 'drag the pin sideways'          { Ui-Drag $pin[0] $pin[1] ($pin[0] + 80) $pin[1] }
Ui-ExpectNew 'Drag of Pin:1 started' 'the drag takes the pin'
Ui-ExpectNew 'Dragged Pin:1 to (' 'the drag kept'
$turn = Ui-LastMatch 'Dragged Pin:1 to \([^)]*\): Joint1 rz ([-0-9.]+) deg'
if ($null -eq $turn) { Ui-Fail 'the drag did not turn Joint1' }
$turn = [double]::Parse($turn, $invariant)
if ([Math]::Abs($turn - 30) -lt 1 -or $turn -lt -90 -or $turn -gt 90) { Ui-Fail "the drag left Joint1 at $turn degrees" }
Write-Host "ok   Joint1 turned to $turn degrees, within its limits"
Ui-Mark
Ui-Step 'undo the drag (Ctrl+Z)'         { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Undo: Drag Pin:1' 'the drag is one undo step'
Ui-Mark
Ui-Step 'joint (J)'                      { Ui-Key 'j' }
Ui-ExpectNew 'Command Joint started' 'Joint started'
Ui-ExpectNew 'Pick places:' 'Joint logs where its picks are'
Ui-Step "pick the cap's top face"        { Ui-ClickPick 'face F6.b0/F6:end(' }
Ui-ExpectLog 'Joint Origin A: 1 face [face F6:end(' "origin A on the cap"
Ui-Step "pick the plate's top face"      { Ui-ClickPick 'face F2.b0/F2:end(' }
Ui-ExpectLog 'Joint Origin B: 1 face [face F2:end(' "origin B on the plate"
Ui-Step 'flip'                           { Ui-ClickLogged 'Panel Joint input flip' }
Ui-ExpectLog 'Joint: Flip = on' 'flipped: the faces meet'
Ui-ExpectLog 'Preview Joint moves O3' 'the preview shows the cap where the joint puts it'
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added joint Joint2 (rigid): placed, moved O3' 'the cap placed by the joint'
Ui-ExpectNew 'Browser joints: Joint1 placed, Joint2 placed' 'the browser lists both joints'

Write-Host "--- Extrude's profile clicks toggle one entry per region (mitcad#199)"
# The design: Part:1 (O1) with Sketch1 (F1): squares A (60), B (40) and C
# (20) nested about the origin, lines c1..c4, c9..c12 and c17..c20 (each
# rectangle's corner points after its lines): the ring a between A and B,
# the ring b between B and C and the square c. Extrude starts with the
# sketch's outline set, the ring a and the square c (mitcad#2194).
$ringA = 'r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
$ringB = 'r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}'
$squareC = 'r{c17[c20,c18],c18[c17,c19],c19[c18,c20],c20[c19,c17]}'
$toggleScript = Join-Path $work 'toggle.json'
$toggle = Join-Path $work 'toggle.mitcad'
Set-Content -Encoding ascii $toggleScript @'
[
  {"cmd": "create_component", "name": "Part"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-30, -30], "width": 60, "height": 60},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-20, -20], "width": 40, "height": 40},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-10, -10], "width": 20, "height": 20}
]
'@
$made = & $cli run $toggleScript --save $toggle
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $toggle)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }
Ui-StartApp 'toggle' @('--open', $toggle)
Ui-ExpectLog "Opened $workLogged/toggle.mitcad" 'the design opened'
# A design opens with the component it was saved with active (mitcad#1678):
# Part.
Ui-ExpectLog 'Opened with C1 active, as saved (unmodified)' 'Part is active'
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-Mark
Ui-Step 'extrude (E)'                    { Ui-Key 'e' }
Ui-ExpectNew "Extrude Profiles: 2 profiles [profile $ringA of F1 in O1; profile $squareC of F1 in O1]" 'the outline set, where Part:1 shows it'
Ui-ExpectNew 'Pick profile F1/' "Sketch1's profiles can be picked"
Ui-Mark
Ui-Step 'click the square c'             { Ui-ClickPick "profile F1/$squareC" }
Ui-ExpectNew "Extrude Profiles: 1 profile [profile $ringA of F1 in O1]" 'the click took the square c out'
Ui-Mark
Ui-Step 'click the ring a'               { Ui-ClickPick "profile F1/$ringA" }
Ui-ExpectNew 'Extrude Profiles: nothing' 'the click took the ring a out'
Ui-Mark
Ui-Step 'click the ring a'               { Ui-ClickPick "profile F1/$ringA" }
Ui-ExpectNew "Extrude Profiles: 1 profile [profile $ringA of F1 in O1]" 'the ring a'
Ui-Mark
Ui-Step 'click the ring b'               { Ui-ClickPick "profile F1/$ringB" }
Ui-ExpectNew 'Extrude Profiles: 2 profiles' 'the ring b too'
Ui-Mark
Ui-Step 'click the square c'             { Ui-ClickPick "profile F1/$squareC" }
Ui-ExpectNew 'Extrude Profiles: 3 profiles' 'all of A'
Ui-Mark
Ui-Step 'click the ring b again'         { Ui-ClickPick "profile F1/$ringB" }
Ui-ExpectNew "Extrude Profiles: 2 profiles [profile $ringA of F1 in O1; profile $squareC of F1 in O1]" 'A minus B plus C'
# A new Extrude starts at 0 mm and builds nothing yet (mitcad#2481).
Ui-Step 'distance 10 mm'                 { Ui-TypeIn 'Panel Extrude input distance' '10 mm' }
Ui-ExpectNew 'Preview Extrude: ok' 'previewed' 30
if ((Ui-LogLines) | Where-Object { $_.Contains('is listed more than once') }) { Ui-Fail 'a profile was listed twice' }
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added extrude (New Body), distance 10' 'the extrusion added' 30
Ui-ExpectNew 'New body ' 'its bodies measured' 30
# Each new body's line logged (mitcad#870: a fixed 500 ms before).
Ui-WaitIdle
# 10 mm of the ring a (60^2 - 40^2) and the square c (20^2), in its bodies.
$lines = Ui-LogLines
$added = 0.0
foreach ($line in $lines[$script:UiMark..($lines.Count - 1)]) {
  if ($line -match 'New body \S+ \(F2\.b\d+\): volume ([0-9.]+) mm3') { $added += [double]::Parse($Matches[1], $invariant) }
}
$expected = 10 * (3600 - 1600 + 400)
if ([Math]::Abs($added - $expected) -gt 1e-6 * $expected) { Ui-Fail "new bodies of $added mm3, expected $expected" }
Write-Host "ok   the odd/even area extruded: $added mm3"

Ui-Finish 'UI Windows workflow test (features)'
