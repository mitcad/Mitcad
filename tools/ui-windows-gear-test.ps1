# SPDX-License-Identifier: MIT
# check-all sources: app/commands/GearCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/gear.rs core/model-leaves/src/features/gear_profile.rs geometry/src/gear.cpp
# check-all sources: core/model-leaves/src/features/gear_profile/cycloid.rs core/model-leaves/src/features/gear_profile/worm.rs
# check-all sources: core/model-leaves/src/features/gear_profile/crown.rs core/model-leaves/src/features/gear_profile/lantern.rs
# check-all sources: core/model-leaves/src/features/gear_profile/hypocycloid.rs core/model-leaves/src/features/gear_profile/spherical.rs
# check-all sources: app/commands/PlaceInputs.cpp core/model/src/features/seat.rs core/model-api/src/seats.rs tools/cli
# check-all sources: tools/ui-windows-next-design-lib.ps1
# Input-driven Windows UI test of Gear (mitcad#472) in the build VM
# (tools/ui-windows-lib.ps1 says how the input is posted); the Linux
# counterpart is tools/ui-gear-test.sh. The Backlash and the Bore Clearance
# start as the printed-fit parameters gear_backlash and shaft_bore_clearance
# (0.2 mm each, mitcad#623):
#   1. Gear in an empty design, placed by a click on the XY plane and both
#      distances 0 (it waits for a pick, mitcad#656): a spur gear of 20
#      teeth, module 2, 10 wide; its note shows the derived diameters
#      (pitch 40, outside 44, root 35). OK makes Gear1 (F1.b0) of the
#      section's area times the width, its teeth thinner by the backlash
#      (12283.094 mm3).
#   2. Gear again: Rack picked by its icon, Mesh With a face of Gear1 (the
#      mesh places a rack, no pick needed), 10 teeth, 12 high: the note shows its pitch line (20 pi = 62.8319 mm) and
#      the centre distance (20 mm); OK makes the rack below the gear
#      (F2.b0, its section's area times the width: 6173.320 mm3).
#   3. On a shaft (mitcad#578), in a design mitcad-cli makes (an 8 mm
#      cylinder 30 high, Cylinder1, F1.b0): Gear (Spur, 20 teeth) with
#      Place On the cylinder's top edge: the note shows the bore the shaft
#      gives with the printed fit (8.2 mm); an offset of 5 mm; OK makes the
#      gear on the shaft (F2.b0: Gear1's volume less the 8.2 mm bore
#      through its 10 mm, 12283.094 - 528.102 = 11754.992 mm3).
# The tooth types of mitcad#2607, each in an empty design, as parts 6 to 12
# of tools/ui-gear-test.sh (mitcad#3639):
#   4. Cycloid picked in the Type list, placed on XY: the note shows its
#      diameters (pitch 40, outside 44, root 35); OK makes Gear1 (Cycloid).
#      Then Cycloid Rack meshing it, 10 teeth, 12 high: the note shows its
#      pitch line and the centre distance (20 mm); OK makes the rack.
#   5. Worm picked in the Type list, placed on XY (Make the Pair on): the
#      note shows the pair's ratio (20 teeth on one start); OK makes the
#      worm and its wheel.
#   6. Crown picked in the Type list, 40 teeth, its teeth 4 mm long, placed
#      on XY: the note shows the ratio to its pinion of 20 teeth (2); OK
#      makes the crown gear and its pinion.
#   7. Lantern picked in the Type list (10 pins of module 2), placed on XY:
#      the note shows its pin circle (20), its discs (24 + pi) and inside
#      its pins (20 - pi); OK makes Gear1. Then Lantern Driver, 30 teeth,
#      placed on XY 40 mm along X and meshing with a pin of Gear1: the note
#      shows the centre distance (40 mm) and the contact ratio; OK makes it.
#   8. Hypocycloid Disc picked in the Type list (11 lobes of module 2),
#      placed on XY, Make the Pair on: the note shows its pin circle (24),
#      the pin ring 0.7 mm off its centre and the ratio (11); OK makes the
#      disc and its pin ring. Then a disc without its pair 100 mm along X,
#      and a Lantern gear of 12 pins meshing with it (the mesh places it):
#      the note shows the centre distance (0.7 mm) and the ratio; OK.
#   9. Spiral Bevel picked in the Type list (20 teeth and a mate of 20,
#      the spiral 35 degrees), Left-Handed on, placed on XY: the note shows
#      its pitch angle (45 degrees) and the pair's ratio (1); OK makes the
#      gear and its mate of the other hand.
#  10. Worm picked in the Type list, Throated on, placed on XY: the note
#      shows the pair's ratio (20 teeth on one start); OK makes the worm
#      and the wheel that wraps round it.
# One start of MitCad: each design is opened (Ctrl+O) or made (Ctrl+N) in
# the running application, as on Linux.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-gear-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-gear'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
. (Join-Path $PSScriptRoot 'ui-windows-next-design-lib.ps1')

Ui-Init $App $Out $QtBin @{ 'solid.gear' = 'F7' } -StepPause 0

# The shaft of part 3, made by mitcad-cli.
$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$shaftJson = Join-Path $work 'shaft.json'
Set-Content -Encoding ascii $shaftJson @'
[
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
    "diameter": 8, "height": 30, "operation": "new_body"}}
]
'@
$shaft = Join-Path $work 'shaft.mitcad'
$output = Ui-Run $cli run $shaftJson --save $shaft
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: $($output -join ' / ')" }

Ui-StartApp 'gear'

Write-Host '--- A spur gear on XY'
Ui-Mark
Ui-Step 'gear (F7)'                      { Ui-Key 'F7' }
Ui-PlaceOnXy 'Gear'
Ui-ExpectNew 'Panel Gear note: Pitch diameter 40 mm, outside 44 mm, root 35 mm' 'the derived diameters shown'
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added gear (Spur), 20 teeth, module 2' 'the gear added' 30
Ui-ExpectVolume 'New body \S+ \(F1\.b0\): volume ([0-9.]+) mm3' 12283.094 'Gear1' 1e-5

Write-Host '--- A rack meshing it'
Ui-Mark
Ui-Step 'gear (F7)'                      { Ui-Key 'F7' }
Ui-ExpectNew 'Command Gear started' 'the panel opened, waiting for a pick' 30
# Rack taken: its icon reached, not covered by the fields under the Type
# row (mitcad#3329).
Ui-Mark
Ui-Step 'Rack'                           { Ui-ClickLogged 'Panel Gear input kind=rack' }
Ui-ExpectNew 'Gear: Type = Rack' 'Rack taken'
Ui-Step 'teeth 10'                       { Ui-TypeIn 'Panel Gear input teeth' '10' }
Ui-Step 'height 12'                      { Ui-TypeIn 'Panel Gear input height' '12' }
Ui-Mark
Ui-Step 'Mesh With'                      { Ui-ClickLogged 'Panel Gear input mesh_with' }
Ui-ExpectNew 'Pick places:' 'the picks are logged'
Ui-ExpectNew 'Pick face F1.b0/F1:' 'a face of Gear1 can be picked'
$face = Ui-LastMatch 'Pick face F1\.b0/(F1:[a-z_]+\(\d+\)) at'
Ui-Mark
Ui-Step "click $face"                    { Ui-ClickPick "face F1.b0/$face at" }
Ui-ExpectNew 'Panel Gear note: Pitch line 62.8319 mm, center distance 20 mm' 'the rack''s pitch line and centre distance shown' 30
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added gear (Rack), 10 teeth, module 2' 'the rack added' 30
Ui-ExpectVolume 'New body \S+ \(F2\.b0\): volume ([0-9.]+) mm3' 6173.320 'the rack' 1e-5

Write-Host '--- A spur gear on a shaft (mitcad#578)'
Ui-OpenNext $shaft
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-ExpectDesign 'Bodies shown: F1.b0' 'the shaft shown'
Ui-Mark
Ui-Step 'gear (F7)'                      { Ui-Key 'F7' }
Ui-ExpectNew 'Command Gear started' 'the panel opened, waiting for a pick' 30
# The panel may keep the rack of part 2: a spur gear of 20 teeth again.
Ui-Step 'Spur'                           { Ui-ClickLogged 'Panel Gear input kind=spur' }
Ui-Step 'teeth 20'                       { Ui-TypeIn 'Panel Gear input teeth' '20' }
Ui-Mark
Ui-Step 'Place On'                       { Ui-ClickLogged 'Panel Gear input at' }
Ui-ExpectNew 'Pick places:' 'the picks are logged'
Ui-ExpectNew 'Pick edge F1.b0/E{F1:side0|F1:top} at' "the shaft's top edge can be picked"
Ui-Mark
Ui-Step "click the shaft's top edge"     { Ui-ClickPick 'edge F1.b0/E{F1:side0|F1:top} at' }
Ui-ExpectNew 'Place Gear: axis edge E{F1:side0|F1:top} of F1.b0' "placed on the shaft's end"
Ui-ExpectNew 'bore 8.2 mm (shaft 8 mm)' 'the bore the shaft gives, with the printed fit' 30
Ui-Mark
Ui-Step 'More'                           { Ui-ClickLogged 'Panel Gear input at_more' }
Ui-Step 'offset 5'                       { Ui-TypeIn 'Panel Gear input at_offset' '5' }
Ui-ExpectNew 'Preview Gear: ok' '5 mm down the shaft previewed' 30
$note = Ui-LastMatch '(Panel Gear note: .*)'
Write-Host "     $note"
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added gear (Spur), 20 teeth, module 2' 'the gear on the shaft added' 30
# Not the rack's line, F2.b0 of the design before.
Ui-ExpectNew ' (F2.b0): volume ' 'its volume logged' 30
Ui-ExpectVolume 'New body \S+ \(F2\.b0\): volume ([0-9.]+) mm3' 11754.992 'the gear with the shaft''s bore' 1e-5

# The steps parts 4 to 10 share (mitcad#3639).
function Gear-Open {
  Ui-Mark
  Ui-Step 'gear (F7)'                    { Ui-Key 'F7' }
  Ui-ExpectNew 'Command Gear started' 'the panel opened, waiting for a pick' 30
}

function Gear-Kind([string]$Kind, [string]$Label) {
  Ui-Mark
  Ui-Step $Label                         { Ui-ClickLogged "Panel Gear input kind=$Kind" }
  Ui-ExpectNew "Gear: Type = $Label" "$Label taken"
}

function Gear-Check([string]$Id, [string]$Label, [string]$Logged, [string]$Description) {
  Ui-Mark
  Ui-Step $Label                         { Ui-ClickLogged "Panel Gear input $Id" }
  Ui-ExpectNew $Logged $Description
}

function Gear-Distance1([string]$Value) {
  Ui-Mark
  Ui-Step "Distance 1: $Value"           { Ui-TypeIn 'Panel Gear input at_offset1' $Value }
  Ui-ExpectNew "Gear Distance 1: $Value = $Value mm" 'Distance 1 typed' 30
}

# Mesh With a face of the body made by feature $Feature (F1, F2); the caller
# expects the note after the click (its mark is set before it).
function Gear-MeshWith([string]$Feature, [string]$What) {
  Ui-Mark
  Ui-Step 'Mesh With'                    { Ui-ClickLogged 'Panel Gear input mesh_with' }
  Ui-ExpectNew 'Pick places:' 'the picks are logged'
  # A gear at a distance along an axis can lie outside the view or under a
  # card: Ui-PickAt then fits the view once (F6) into the room the cards
  # leave, and the face is read from the places logged after it.
  $null = Ui-PickAt "face ${Feature}.b0/${Feature}:"
  Write-Host "ok   a face of $What can be picked"
  $face = Ui-LastMatch "Pick face ${Feature}\.b0/(${Feature}:[a-z_]+\(\d+\)) at"
  if (-not $face) { Ui-Fail "no face of $What to pick" }
  Ui-Mark
  Ui-Step "click $face"                  { Ui-ClickPick "face ${Feature}.b0/$face at" }
}

function Gear-Note {
  $note = Ui-LastLineWith 'Panel Gear note: ' -Start
  Write-Host "     $note"
}

function Gear-Ok([string]$Added, [string]$Description) {
  Ui-Mark
  Ui-Step 'OK (Enter)'                   { Ui-Key 'Return' }
  Ui-ExpectNew $Added $Description 30
}

function Gear-NoRecomputeFailure {
  if (Ui-DesignLines | Where-Object { $_.Contains('Recompute failed') }) { Ui-Fail 'a recompute failed' }
}

Write-Host '--- Cycloidal teeth (mitcad#2607): a gear and a rack meshing it'
Ui-NewNext
Gear-Open
Gear-Kind 'cycloid' 'Cycloid'
Ui-PlaceOnXy 'Gear'
Ui-ExpectNew 'Panel Gear note: Pitch diameter 40 mm, outside 44 mm, root 35 mm' 'the cycloid gear''s diameters shown'
Gear-Ok 'Added gear (Cycloid), 20 teeth, module 2' 'the cycloid gear added'
Gear-Open
Gear-Kind 'cycloid_rack' 'Cycloid Rack'
Ui-Step 'teeth 10'                       { Ui-TypeIn 'Panel Gear input teeth' '10' }
Ui-Step 'height 12'                      { Ui-TypeIn 'Panel Gear input height' '12' }
Gear-MeshWith 'F1' 'the cycloid gear'
Ui-ExpectNew 'Panel Gear note: Pitch line 62.8319 mm, center distance 20 mm' 'the cycloid rack''s pitch line and centre distance shown' 30
Gear-Ok 'Added gear (Cycloid Rack), 10 teeth, module 2' 'the cycloid rack added'
Gear-NoRecomputeFailure

Write-Host '--- A worm and its wheel (mitcad#2607)'
Ui-NewNext
Gear-Open
Gear-Kind 'worm' 'Worm'
Ui-PlaceOnXy 'Gear'
Ui-ExpectNew 'ratio 20' 'the worm and its wheel of 20 teeth shown with their ratio' 30
Gear-Note
Gear-Ok 'Added gear (Worm), 1 starts, module 2' 'the worm and its wheel added'
Gear-NoRecomputeFailure

Write-Host '--- A crown gear and its pinion (mitcad#2607)'
Ui-NewNext
Gear-Open
Gear-Kind 'crown' 'Crown'
Ui-Step 'teeth 40'                       { Ui-TypeIn 'Panel Gear input teeth' '40' }
Ui-Step 'face width 4'                   { Ui-TypeIn 'Panel Gear input face_width' '4' }
Ui-PlaceOnXy 'Gear'
Ui-ExpectNew 'ratio 2' 'the crown gear and its pinion of 20 teeth shown with their ratio' 30
Gear-Note
Gear-Ok 'Added gear (Crown), 40 teeth, module 2' 'the crown gear and its pinion added'
Gear-NoRecomputeFailure

Write-Host '--- A lantern gear and its driver (mitcad#2607)'
Ui-NewNext
Gear-Open
Gear-Kind 'lantern' 'Lantern'
Ui-PlaceOnXy 'Gear'
Ui-ExpectNew 'Panel Gear note: Pitch diameter 20 mm, outside 27.1416 mm, inside 16.8584 mm' 'the lantern gear''s pin circle, discs and inside shown' 30
Gear-Ok 'Added gear (Lantern), 10 pins, module 2' 'the lantern gear added'
Gear-Open
Gear-Kind 'lantern_driver' 'Lantern Driver'
Ui-Step 'teeth 30'                       { Ui-TypeIn 'Panel Gear input teeth' '30' }
Ui-PlaceOnXy 'Gear'
Gear-Distance1 '40'
Gear-MeshWith 'F1' 'the lantern gear'
Ui-ExpectNew 'center distance 40 mm, ratio 0.3333, contact ratio ' 'the driver''s centre distance, ratio and contact ratio shown' 30
Gear-Note
Gear-Ok 'Added gear (Lantern Driver), 30 teeth, module 2' 'the driver added'
Gear-NoRecomputeFailure

Write-Host '--- A hypocycloid disc and its pin rings (mitcad#2607)'
Ui-NewNext
Gear-Open
Gear-Kind 'hypocycloid_disc' 'Hypocycloid Disc'
Ui-PlaceOnXy 'Gear'
Ui-ExpectNew 'center distance 0.7 mm, ratio 11' 'the disc''s pin ring 0.7 mm off its centre and the drive''s ratio shown' 30
$note = Ui-LastLineWith 'Panel Gear note: ' -Start
if (-not "$note".StartsWith('Panel Gear note: Pin circle 24 mm, outside ')) { Ui-Fail "the disc's pin circle not shown: $note" }
Gear-Note
Gear-Ok 'Added gear (Hypocycloid Disc), 11 lobes, module 2' 'the disc and its pin ring added'
Gear-NoRecomputeFailure
Gear-Open
Gear-Kind 'hypocycloid_disc' 'Hypocycloid Disc'
Gear-Check 'pair' 'Make the Pair off' 'Gear: Make the Pair = off' 'the disc alone'
Ui-PlaceOnXy 'Gear'
Gear-Distance1 '100'
Gear-Ok 'Added gear (Hypocycloid Disc), 11 lobes, module 2' 'the disc alone added'
Gear-Open
Gear-Kind 'lantern' 'Lantern'
Ui-Step 'pins 12'                        { Ui-TypeIn 'Panel Gear input pins' '12' }
Gear-MeshWith 'F2' 'the second disc'
Ui-ExpectNew 'center distance 0.7 mm, ratio 11' 'the lantern gear''s centre 0.7 mm off the disc''s, the ratio shown' 30
Gear-Note
Gear-Ok 'Added gear (Lantern), 12 pins, module 2' 'the lantern gear around the disc added'
Gear-NoRecomputeFailure

Write-Host '--- A spiral bevel pair (mitcad#2607)'
Ui-NewNext
Gear-Open
Gear-Kind 'spiral_bevel' 'Spiral Bevel'
Gear-Check 'left_handed' 'Left-Handed on' 'Gear: Left-Handed = on' 'a left-hand spiral'
Ui-PlaceOnXy 'Gear'
# "pitch angle 45<degree sign>, ratio 1": the sign left out of the pattern,
# as this file is ASCII.
Ui-ExpectNew 'pitch angle 45' 'the pair''s pitch angle shown' 30
$note = Ui-LastLineWith 'Panel Gear note: ' -Start
if ("$note" -notmatch 'pitch angle 45\D{0,2}, ratio 1(?![0-9.])') { Ui-Fail "the pair's pitch angle 45 and ratio 1 not shown: $note" }
Write-Host 'ok   the pair''s ratio shown'
Gear-Note
Gear-Ok 'Added gear (Spiral Bevel), 20 teeth, module 2' 'the spiral bevel gear and its mate added'
Gear-NoRecomputeFailure

Write-Host '--- A worm and its throated wheel (mitcad#2607)'
Ui-NewNext
Gear-Open
Gear-Kind 'worm' 'Worm'
Gear-Check 'throated' 'Throated on' 'Gear: Throated = on' 'the wheel the pair makes throated'
Ui-PlaceOnXy 'Gear'
Ui-ExpectNew 'ratio 20' 'the worm and its throated wheel of 20 teeth shown with their ratio' 30
Gear-Note
Gear-Ok 'Added gear (Worm), 1 starts, module 2' 'the worm and its throated wheel added'
Gear-NoRecomputeFailure

Ui-Finish 'UI Windows gear test'
