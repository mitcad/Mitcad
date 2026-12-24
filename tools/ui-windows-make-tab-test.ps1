# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/MainWindowMake.cpp app/print/MakeBodyCard.cpp app/browser/BrowserPanel.cpp
# check-all sources: core/model-api/src/body_notes.rs core/model-api/src/cut_sheets.rs tools/cli
# check-all sources: core/model-api/src/annotations.rs app/MainWindowMeasurements.cpp app/view/MeasurementOverlay.cpp
# check-all sources: app/print/PrintValueChoices.cpp app/print/PrintValuePicker.cpp app/MainWindowSelectionCreate.cpp
# check-all sources: app/framework/PickerComboBox.cpp app/browser/LibraryPicker.cpp app/print/ProfilePickerRows.cpp
# check-all sources: app/print/SlicerMaterialRows.cpp app/print/MaterialsDialog.cpp app/print/MaterialMenuChoices.cpp
# Input-driven Windows UI test of the Make workspace's tabs (mitcad#1049;
# 3D Print, Laser and CNC since the owner's split of 18.11.2026) in the build VM
# (tools/ui-windows-lib.ps1 says how the input is posted), as
# tools/ui-make-tab-test.sh on Linux, on its design: a sheet-metal plate
# with its flat pattern (Body1) and a 40 x 30 x 10 block with a
# counterbored hole (Body2) that sets Walls 5 of its own; the design prints
# with the printer Bench and the process Standard.
#   1. The tabs Solid, Surface, Mesh, Sheet Parts, Assembly, Build, 3D Print, Laser, CNC
#      and Manage (mitcad#1975); 3D Print's groups Printers and Prepare
#      (every command a button), Laser's Export, CNC's Setup, 2D Milling,
#      3D Milling, Turning and Toolpath, and on each Materials (the
#      Material tool), Annotate and Inspect, their menus (CNC's commands
#      listed, those that need a setup disabled). The Browser marks Body2
#      on the 3D Print tab.
#   2. The moved commands from their new places: Edit Materials... (the
#      Manage tab's Materials group; run by a shortcut of the test's),
#      Printers... and Processes... (mitcad#1135), Print Analysis, Send to Slicer and
#      Export Flat Pattern... (its DXF written, from the Laser tab); Export
#      Face as DXF... on Body2's top face, which opens its panel with the
#      face for its Outline (mitcad#5281) and writes the body's outline
#      along it (Body along the face).
#   3. The Annotate group places each kind: Dimension and Note from their
#      buttons (the note previewed before Add, then added where its preview
#      was, mitcad#1097), Datum Label, Feature Control Frame, Hole Callout,
#      Material Note and Process Note by shortcuts of the test's (their menu entries are
#      in the Linux test: the input goes to the main window's places only).
#   4. Body2's card on the Make tab: Walls 5 set on the body, typed 3 there,
#      one Undo back to 5; the Make section inside the selection card, its
#      frame whole, the same margin on both sides (mitcad#1178: the design
#      has a process of a long name, which made it wider). Body1's card
#      (mitcad#1178): no Create row, no print values of its own; Add Print
#      Value... and "Walls" typed in its picker add the process's 2 walls
#      to Body1 with the body's icon, its field focused; 4 typed there is
#      set; its remove button clears it; one Undo puts 4 back. None on the
#      Solid tab, nor markers.
#   4c. The card's Printer and Process pickers (mitcad#1239), on a second
#      design with the printer Bench but none chosen, and My library with
#      the processes Coarse @Alpha and Fine @Bench: the rows Printer,
#      Process, Material; the Printer picker lists Bench, "Bench" typed
#      and Enter make it the design's printer (the root's) and Undo gives
#      Slicer default again; chosen again, the Process picker lists Bench's
#      library process first, and choosing it sets it on the body (one undo
#      step); the Printer picker's last row, Printers..., opens the Printers
#      manager on Bench.
#   4d. The card's Material picker (mitcad#1411), on a box in a project
#      whose library has Project PETG, and My library with Shop TPU: both
#      under their headings (This project, My library); Shop TPU chosen is
#      the body's, copied into the design (under This design then), one
#      undo step takes both back; Edit materials..., the picker's last row,
#      opens the Materials window for the body.
#   5. The Floating layout: the 3D Print tab and Dimension from it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-make-tab-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-make-tab'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{
  'make.datum_label' = 'Shift+F3'; 'make.frame' = 'Shift+F4'; 'make.hole_callout' = 'Shift+F5'
  'make.material_note' = 'Shift+F6'; 'make.process_note' = 'Shift+F7'; 'solid.materials' = 'Shift+F8' } -StepPause 0
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$workLogged = $work -replace '\\', '/'

$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$modelJson = Join-Path $work 'make.json'
$design = Join-Path $work 'make.mitcad'
Set-Content -Encoding ascii $modelJson @'
[
  {"cmd":"add_feature","def":{"type":"sheet_rules","thickness":1,"bend_radius":2,"allowance":{"type":"k_factor","k":0.4},"reference_side":"front","bend_relief":{"type":"rectangular","width":1,"depth":1},"corner_relief":{"type":"round","width":2,"depth":2}}},
  {"cmd":"sketch.create"},
  {"cmd":"sketch.add_rectangle","sketch":"F2","corner":[-40,0],"width":30,"height":20},
  {"cmd":"add_feature","def":{"type":"sheet_face","rules":"F1","profiles":[{"sketch":"F2","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}},
  {"cmd":"set_flat_pattern","body":"F3.b0"},
  {"cmd":"sketch.create"},
  {"cmd":"sketch.add_rectangle","sketch":"F4","corner":[0,0],"width":40,"height":30},
  {"cmd":"add_feature","def":{"type":"extrude","profiles":[{"sketch":"F4","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent":{"type":"distance","distance":10},"operation":"new_body"}},
  {"cmd":"add_feature","def":{"type":"hole",
    "placement":{"type":"face","body":"F5.b0","face":"F5:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})","points":[[20,15,10]]},
    "diameter":6.6,"extent":{"type":"through_all"},
    "kind":{"type":"counterbore","diameter":11,"depth":4}}},
  {"cmd":"create_print_profile","kind":"printer","name":"Bench","values":{"nozzle_diameter":0.4}},
  {"cmd":"create_print_profile","kind":"process","name":"Standard","values":{"layer_height":0.2,"perimeters":2}},
  {"cmd":"set_property","owner":"C0","set":"Print Printer","key":"profile","value":"bench"},
  {"cmd":"set_property","owner":"C0","set":"Print Process","key":"profile","value":"standard"},
  {"cmd":"set_property","owner":"F5.b0","set":"Print Process","key":"perimeters","value":5},
  {"cmd":"create_print_profile","kind":"process","name":"Fine detail 0.12 mm layers with extra walls and a slow outer wall","values":{"layer_height":0.12}}
]
'@
$output = Ui-Run $cli run $modelJson --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: $($output -join ' / ')" }
# The card's pickers (mitcad#1239): a box with the printer Bench in the
# design, none chosen, no process.
$pickersJson = Join-Path $work 'pickers.json'
$pickers = Join-Path $work 'pickers.mitcad'
Set-Content -Encoding ascii $pickersJson @'
[
  {"cmd":"add_feature","def":{"type":"box","plane":"xy","corner":[-10,-10],"length":20,"width":20,"height":20,"operation":"new_body"}},
  {"cmd":"create_print_profile","kind":"printer","name":"Bench","values":{"nozzle_diameter":0.4}}
]
'@
$output = Ui-Run $cli run $pickersJson --save $pickers
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli (pickers): $($output -join ' / ')" }
# My library in the test's own folder: a process for Bench and one for
# another printer, by their names' @.
$library = Join-Path $work 'print-library'
$env:MITCAD_PRINT_LIBRARY_DIR = $library
New-Item -ItemType Directory -Force (Join-Path $library 'print\processes') | Out-Null
foreach ($process in @(@('fine-bench', 'Fine @Bench', '0.12'), @('coarse-alpha', 'Coarse @Alpha', '0.28'))) {
  Set-Content -Encoding ascii (Join-Path $library "print\processes\$($process[0]).json") `
    ('{"format": "mitcad-print-item", "version": 1, "profile": {"id": "' + $process[0] + '", "name": "' + $process[1] +
     '", "kind": "process", "values": {"layer_height": ' + $process[2] + '}, "version": 1}}')
}
# The card's Material picker (mitcad#1411): a box in a project whose
# library has the material Project PETG; My library gets Shop TPU before
# that part starts (Material-Item writes an item file as Save to does).
$project = Join-Path $work 'project'
New-Item -ItemType Directory -Force (Join-Path $project '.mitcad') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $project 'print-library\materials') | Out-Null
Set-Content -Encoding ascii (Join-Path $project '.mitcad\project.json') '{"format": "mitcad-project", "version": 1}'
function Material-Item([string]$Folder, [string]$Id, [string]$Name, [string]$Type) {
  Set-Content -Encoding ascii (Join-Path $Folder "$Id.json") `
    ('{"format": "mitcad-print-item", "version": 1, "material": {"id": "' + $Id + '", "name": "' + $Name +
     '", "density": 1.25, "filament": {"filament_type": "' + $Type + '", "temperature": 230}, "version": 1}}')
}
Material-Item (Join-Path $project 'print-library\materials') 'project_petg' 'Project PETG' 'PETG'
$materialJson = Join-Path $work 'material.json'
$materialDesign = Join-Path $project 'material.mitcad'
Set-Content -Encoding ascii $materialJson @'
[
  {"cmd":"add_feature","def":{"type":"box","plane":"xy","corner":[-10,-10],"length":20,"width":20,"height":20,"operation":"new_body"}}
]
'@
$output = Ui-Run $cli run $materialJson --save $materialDesign
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli (material): $($output -join ' / ')" }

$ellipsis = [string][char]0x2026
# Group-Menu "TAB/GROUP" "entries": the group's menu opened, its entries
# (an ellipsis as three dots) checked, closed.
function Group-Menu([string]$Group, [string]$Entries) {
  Ui-Mark
  Ui-Step "open the $Group menu"           { Ui-ClickLogged "Ribbon $Group" }
  Ui-ExpectNew "Ribbon menu ${Group}: " "the $Group menu opened"
  $shown = "$(Ui-LastMatch "^Ribbon menu ${Group}: (.*)$")".Replace($ellipsis, '...')
  if ($shown -ne $Entries) { Ui-Fail "the $Group menu is '$shown', not '$Entries'" }
  Write-Host "ok   the $Group menu: $Entries"
  Ui-Step 'close it (Escape)'              { Ui-Key 'Escape' }
}
# Save-Path "dialog title" path: a path typed into the file dialog.
function Save-Path([string]$Title, [string]$Path) {
  Ui-Step "type $Path" {
    Ui-FocusDialog $Title
    Ui-Key 'ctrl+a'
    Ui-Type $Path
    Start-Sleep -Milliseconds 300
    Ui-Key 'Return'
    Ui-FocusMain
  }
}
# Annotate "key or button" "command" "pick": an Annotate panel started, its
# one pick made, added (Enter).
function Annotate([string]$Start, [string]$Command, [string]$Pick) {
  Ui-Mark
  if ($Start.StartsWith('Ribbon ')) {
    Ui-Step $Command                       { Ui-ClickLogged $Start }
  } else {
    Ui-Step "$Command ($Start)"            { Ui-Key $Start }
  }
  Ui-ExpectNew "Command $Command started" "$Command started"
  Ui-Step "pick $Pick"                     { Ui-ClickPick $Pick }
}

# Section-Fits "Make": the selection card's section as last logged
# (mitcad#1178): inside the card and what of it shows, its right frame
# whole, with the same margin on both sides unless the page scrolls.
function Section-Fits([string]$Name) {
  $line = "$(Ui-LastLineWith "Selection card section ${Name}: ")"
  $m = [regex]::Match($line, ': (-?\d+)\.\.(-?\d+) of card (-?\d+)\.\.(-?\d+), visible to (-?\d+)')
  if (-not $m.Success) { Ui-Fail "no place logged for the $Name section ($line)" }
  $l = [int]$m.Groups[1].Value; $r = [int]$m.Groups[2].Value
  $cl = [int]$m.Groups[3].Value; $cr = [int]$m.Groups[4].Value; $vr = [int]$m.Groups[5].Value
  if ($l -lt $cl -or $r -gt $cr -or $r -gt $vr) { Ui-Fail "the $Name section runs past the card: $line" }
  if (-not $line.EndsWith(', scrolled') -and [Math]::Abs(($l - $cl) - ($cr - $r)) -gt 1) {
    Ui-Fail "the $Name section's margins differ (left $($l - $cl), right $($cr - $r)): $line"
  }
  Write-Host "ok   the $Name section inside the card ($l..$r of $cl..$cr, visible to $vr)"
}

$top = 'face F5.b0/F5:end(r{c1'
$cbore = 'face F5.b0/F6:hole0.cbore_wall'

Ui-StartApp 'make-tab' @('--open', $design, '--no-native-dialogs')
Ui-ExpectLog "Opened $workLogged/make.mitcad" 'the design opened'
Ui-Step 'fit (F6)'                         { Ui-Key 'F6' }
Ui-ExpectLog 'Browser Make markers: none' 'no markers on the Solid tab'

Write-Host "--- 1. The Make workspace's tabs and their groups"
# The Docked tab row's selector (mitcad#2082): Design's tabs in sight,
# Make's in its own workspace until it is chosen (Ui-ClickTab chooses it).
foreach ($tab in 'SOLID', 'SURFACE', 'MESH', 'SHEET PARTS', 'ASSEMBLY', 'BUILD', 'MANAGE') {
  Ui-ExpectLog "Ribbon tab $tab at" "the $tab tab"
}
foreach ($tab in 'MAKE_PRINT', 'MAKE_LASER', 'MAKE_CNC') {
  Ui-ExpectLog "Ribbon tab $tab out of sight" "the $tab tab in the Make workspace"
}
$annotate = 'Dimension | Add Annotation... | Datum Label | Feature Control Frame | Hole Callout | Material Note | Process Note | - | Annotations...'
$inspect = 'Measure | Interference | Section Analysis | Physical Properties | Center of Mass | Add Comment'
Ui-Mark
Ui-Step 'the 3D Print tab'                 { Ui-ClickTab 'MAKE_PRINT' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_PRINT' 'the 3D Print tab shown'
foreach ($group in 'SLICE', 'PRINTERS', 'PREPARE', 'MATERIALS', 'ANNOTATE', 'INSPECT') {
  Ui-ExpectNew "Ribbon MAKE_PRINT/$group at" "its $group group"
}
Ui-ExpectNew 'Browser Make markers: Root/Bodies/Body2: Own print settings: Walls' 'Body2 marked'
# Groups of one command: a plain caption, no menu (mitcad#5947).
Ui-ExpectLog 'Ribbon group MAKE_PRINT/SLICE caption plain: one command' 'the Slice caption plain'
Group-Menu 'MAKE_PRINT/PRINTERS' 'Printers... | Processes... | Plates...'
Group-Menu 'MAKE_PRINT/PREPARE' 'Print Analysis | Split for Print Bed | Print Regions | Support Regions | Print Appearance'
Ui-ExpectLog 'Ribbon group MAKE_PRINT/MATERIALS caption plain: one command' 'the Materials caption plain'
Group-Menu 'MAKE_PRINT/ANNOTATE' $annotate
Group-Menu 'MAKE_PRINT/INSPECT' $inspect
# Every command of 3D Print's own groups a button of its own (the owner,
# 18.11.2026).
foreach ($id in 'make.printers', 'make.processes', 'make.plates', 'inspect.print_analysis', 'make.split_for_bed', 'make.print_regions', 'make.support_regions', 'make.print_appearance', 'make.print3d') {
  Ui-ExpectLog "Ribbon button $id at" "$id a button on the 3D Print tab"
}
Ui-Mark
Ui-Step 'the Laser tab'                    { Ui-ClickTab 'MAKE_LASER' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_LASER' 'the Laser tab shown'
foreach ($group in 'NEST', 'EXPORT', 'MATERIALS', 'ANNOTATE', 'INSPECT') {
  Ui-ExpectNew "Ribbon MAKE_LASER/$group at" "its $group group"
}
Group-Menu 'MAKE_LASER/EXPORT' 'Export Flat Pattern... | Export Bend Table... | Export Face as DXF...'
Group-Menu 'MAKE_LASER/ANNOTATE' $annotate
Ui-Mark
Ui-Step 'the CNC tab'                      { Ui-ClickTab 'MAKE_CNC' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_CNC' 'the CNC tab shown'
foreach ($group in 'SETUP', '2D MILLING', '3D MILLING', 'TURNING', 'TOOLPATH', 'MATERIALS', 'ANNOTATE', 'INSPECT') {
  Ui-ExpectNew "Ribbon MAKE_CNC/$group at" "its $group group"
}
Group-Menu 'MAKE_CNC/SETUP' 'New Setup | New Pattern | Machines and Tools... | Tool Library... | Nest Parts... | Export Nest PDF... | - | Send to JLCCNC...'
Group-Menu 'MAKE_CNC/2D MILLING' 'Facing | Contour | Trace | 2D Chamfer | V-Carve | Pocket | Adaptive Clearing | Rest Machining | Drill | Helical Bore | Thread Milling | Router Edge Milling'
Group-Menu 'MAKE_CNC/3D MILLING' '3D Adaptive Clearing | 3D Roughing | Raster Finishing | Waterline Finishing | Horizontal Finishing | Round Finishing | Deburr'
Group-Menu 'MAKE_CNC/TURNING' 'Turn Facing | Turn Roughing | Turn Finishing | Turn Drill | Grooving | Parting Off | Threading | Points Profile'
Group-Menu 'MAKE_CNC/TOOLPATH' 'Generate | Simulate | Post Process...'
Group-Menu 'MAKE_CNC/INSPECT' $inspect

Write-Host '--- 2. The moved commands from their new places'
# Manage is Design's: that workspace chosen first.
Ui-Step 'the Design workspace'             { Ui-Workspace 'DESIGN' }
Ui-Mark
Ui-Step 'the Manage tab'                   { Ui-ClickTab 'MANAGE' }
Ui-ExpectNew 'Ribbon tab shown: MANAGE' 'the Manage tab shown'
Group-Menu 'MANAGE/MATERIALS' 'Edit Materials... | Edit Appearances...'
Ui-Mark
Ui-Step 'Edit Materials... (Shift+F8)'     { Ui-Key 'shift+F8' }
Ui-ExpectNew 'Materials opened' 'the Materials window'
Ui-Step 'close it (Escape)'                { Ui-FocusDialog '^Materials$'; Ui-Key 'Escape'; Ui-FocusMain }
Ui-Mark
Ui-Step 'the 3D Print tab'                 { Ui-ClickTab 'MAKE_PRINT' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_PRINT' 'the 3D Print tab shown again'
Ui-Mark
Ui-Step 'Printers...'                      { Ui-ClickLogged 'Ribbon button make.printers' }
Ui-ExpectNew 'Printers opened' 'the Printers manager (mitcad#1135)'
Ui-Step 'close it (Escape)'                { Ui-FocusDialog '^Printers$'; Ui-Key 'Escape'; Ui-FocusMain }
Ui-Mark
Ui-Step 'Processes...'                     { Ui-ClickLogged 'Ribbon button make.processes' }
Ui-ExpectNew 'Processes opened' 'the Processes manager'
Ui-Step 'close it (Escape)'                { Ui-FocusDialog '^Processes$'; Ui-Key 'Escape'; Ui-FocusMain }
Ui-Mark
Ui-Step 'Print Analysis'                   { Ui-ClickLogged 'Ribbon button inspect.print_analysis' }
Ui-ExpectNew 'Command Print Analysis started' 'Print Analysis'
Ui-Step 'cancel (Escape)'                  { Ui-Key 'Escape' }
Ui-ExpectNew 'Command Print Analysis cancelled' 'cancelled'
Ui-Mark
Ui-Step 'Send to Slicer'                   { Ui-ClickLogged 'Ribbon button make.print3d' }
Ui-ExpectNew 'Command Send to Slicer started' 'Send to Slicer (once 3D Print)'
Ui-Step 'cancel (Escape)'                  { Ui-Key 'Escape' }
Ui-ExpectNew 'Command Send to Slicer cancelled' 'cancelled'
Ui-Mark
Ui-Step 'the Laser tab'                    { Ui-ClickTab 'MAKE_LASER' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_LASER' 'the Laser tab shown again'
Ui-Mark
Ui-Step 'Export Flat Pattern...'           { Ui-ClickLogged 'Ribbon button sheet.export_dxf' }
Save-Path 'Export Flat Pattern' (Join-Path $work 'flat.dxf')
Ui-ExpectNew "Exported $workLogged/flat.dxf: dxf flat pattern of Body1" 'the flat pattern written' 30
# The faces' pick places are logged while a command's input takes faces:
# Dimension started and cancelled.
Ui-Mark
Ui-Step 'Dimension'                        { Ui-ClickLogged 'Ribbon button make.dimension' }
Ui-ExpectNew "Pick $top" 'the top face''s pick place'
Ui-Step 'cancel (Escape)'                  { Ui-Key 'Escape' }
Ui-ExpectNew 'Command Dimension cancelled' 'cancelled'
Ui-Mark
Ui-Step 'select Body2''s top face'         { Ui-ClickPick $top }
Ui-ExpectNew 'Selected: 1 face' 'the top face selected'
Ui-Step 'Export Face as DXF...'            { Ui-ClickLogged 'Ribbon button make.export_face_dxf' }
Ui-ExpectNew 'Export Face as DXF: a planar face selected, the panel opens with it' 'the panel with the face (mitcad#5281)'
Ui-Step 'Export (Enter)'                   { Ui-Key 'Return' }
Save-Path 'Export Face as DXF' (Join-Path $work 'face.dxf')
Ui-ExpectNew "Exported $workLogged/face.dxf: dxf outline of Body2 along F5:end(" 'the face''s outline written' 30
if (-not (Test-Path (Join-Path $work 'face.dxf'))) { Ui-Fail 'no face DXF' }
Ui-Step 'clear the selection (Escape)'     { Ui-Key 'Escape' }

Write-Host '--- 3. The Annotate group places each kind'
Ui-Mark
Ui-Step 'the 3D Print tab'                 { Ui-ClickTab 'MAKE_PRINT' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_PRINT' 'the 3D Print tab shown for Annotate'
Annotate 'Ribbon button make.dimension' 'Dimension' $cbore
Ui-ExpectNew 'Dimension Selection 1: 1 face' 'the round face picked'
Ui-Step 'add (Enter)'                      { Ui-Key 'Return' }
Ui-ExpectNew 'Annotation kept: Diameter1' 'the counterbore''s diameter kept'
Annotate 'Ribbon button make.note' "Add Annotation$ellipsis" $top
Ui-ExpectNew "Add Annotation$ellipsis Pick: 1 face" 'the top face picked'
Ui-Step 'its text'                         { Ui-TypeIn "Panel Add Annotation$ellipsis input text" 'Deburr' }
# Its preview before Add (mitcad#1097): the note the model places in the
# view, drawn dimmed; added, the note is where its preview was.
Ui-ExpectNew 'Annotation preview: Note1 note' 'the note previewed before Add'
Ui-ExpectNew 'Annotation preview drawn: Note1 = Deburr' 'the preview drawn with its text'
$preview = Ui-LoggedAt 'Annotation preview label Note1'
Ui-Mark
Ui-Step 'add (Ctrl+Enter)'                 { Ui-Key 'ctrl+Return' }
Ui-ExpectNew 'Annotation kept: Note1' 'the note added'
Ui-ExpectNew 'Annotation preview drawn: none' 'the preview gone with the panel'
$added = Ui-LoggedAt 'Annotation label Note1'
if ($added[0] -ne $preview[0] -or $added[1] -ne $preview[1]) {
  Ui-Fail "Note1's text at $($added -join ','), its preview's at $($preview -join ',')"
}
Write-Host "ok   the note added where its preview was ($($added -join ','))"
Annotate 'shift+F3' 'Datum Label' $top
Ui-Step 'add (Enter)'                      { Ui-Key 'Return' }
Ui-ExpectNew 'Annotation kept: DatumA' 'the datum label added'
Annotate 'shift+F4' 'Feature Control Frame' $top
Ui-ExpectNew 'Panel Feature Control Frame action tolerance.0 at' 'Tolerance... placed'
Ui-Step 'Tolerance...'                     { Ui-ClickLogged 'Panel Feature Control Frame action tolerance.0' }
Ui-ExpectNew 'Feature Control Frame dialog opened: ' 'the frame''s dialog'
Ui-Step 'OK (Enter)'                       { Ui-FocusDialog '^Feature Control Frame$'; Ui-Key 'Return'; Ui-FocusMain }
Ui-ExpectNew 'Feature Control Frame tolerance chosen: ' 'its tolerance chosen'
Ui-Step 'add (Enter)'                      { Ui-Key 'Return' }
Ui-ExpectNew 'Annotation kept: Frame1' 'the frame added'
Annotate 'shift+F5' 'Hole Callout' $cbore
Ui-Step 'add (Enter)'                      { Ui-Key 'Return' }
Ui-ExpectNew 'Annotation kept: HoleCallout1' 'the hole callout added'
Annotate 'shift+F6' 'Material Note' $top
Ui-Step 'add (Enter)'                      { Ui-Key 'Return' }
Ui-ExpectNew 'Annotation kept: Material1' 'the material note added'
Annotate 'shift+F7' 'Process Note' $top
Ui-Step 'add (Enter)'                      { Ui-Key 'Return' }
Ui-ExpectNew 'Annotation kept: ProcessNote1' 'the process note added'
Ui-ExpectNew 'ProcessNote1 = Printer: Bench / Process: Standard / Walls: 5' 'written from the body''s print settings'

Write-Host '--- 4. The selected body''s card'
Ui-Mark
Ui-Step 'select Body2 in the Browser'      { Ui-ClickLogged 'Browser Root/Bodies/Body2' }
Ui-ExpectNew 'printer Bench (component Root); process Standard (component Root); own: Walls = 5 (body Body2)' 'the card with Walls set on the body'
Ui-ExpectNew 'Make card value perimeters at' 'Walls'' field placed'
Ui-Mark
Ui-Step 'Walls 3'                          { Ui-ClickLogged 'Make card value perimeters'; Ui-SyncOr 200; Ui-Key 'ctrl+a'; Ui-Type '3'; Ui-Key 'Return' }
Ui-ExpectNew 'Make card Walls set: 3' 'set on the body'
Ui-ExpectNew 'own: Walls = 3 (body Body2)' 'the card shows 3'
Ui-Mark
Ui-Step 'undo (Ctrl+Z)'                    { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'own: Walls = 5 (body Body2)' 'one undo step: 5 again'
Ui-ExpectNew 'Selection card section Make: ' 'the Make section''s place logged'
Section-Fits 'Make'

Write-Host '--- 4b. Add Print Value... and the remove button (mitcad#1178)'
Ui-Mark
Ui-Step 'select Body1 in the Browser'      { Ui-ClickLogged 'Browser Root/Bodies/Body1' }
Ui-ExpectNew 'Make card: Body1: ' 'Body1''s card'
Ui-ExpectNew 'process Standard (component Root); own: none' 'no print values of its own'
Ui-ExpectNew 'Make card add value at' 'Add Print Value... placed'
# The row is logged only when it changes, from "none" at start: no line
# yet means none.
$create = "$(Ui-LastLineWith 'Selection card create: ' -Start)"
if ($create -ne '' -and $create -ne 'Selection card create: none') { Ui-Fail "a Create row on the Make tab: $create" }
Write-Host 'ok   no Create row on the Make tab'
Ui-Mark
Ui-Step 'Add Print Value...'               { Ui-ClickLogged 'Make card add value' }
Ui-ExpectNew 'Add print value opened for Body1: ' 'the picker opened'
Ui-Step 'search Walls'                     { Ui-FocusDialog '^Add Print Value$'; Ui-Type 'Walls' }
Ui-ExpectNew 'Add print value search: Walls: ' 'Walls searched'
$search = "$(Ui-LastLineWith 'Add print value search: ')"
if (-not $search.Contains(', current perimeters')) { Ui-Fail "Walls is not the current setting: $search" }
Write-Host 'ok   Walls first'
Ui-Step 'add (Enter)'                      { Ui-Key 'Return'; Ui-FocusMain }
Ui-ExpectNew 'Add print value chose perimeters' 'Walls chosen'
Ui-ExpectNew 'Make card Walls added: 2' 'added to Body1 at the process''s 2'
Ui-ExpectNew 'process Standard (component Root); own: Walls = 2 (body Body1)' 'its row on the body'
Ui-ExpectNew 'Make card value perimeters icon body' 'with the body''s icon'
Ui-ExpectNew 'Make card value perimeters focused' 'its field focused'
Ui-ExpectNew 'Make card remove perimeters at' 'its remove button'
Ui-ExpectNew 'Root/Bodies/Body1: Own print settings: Walls' 'the Browser marks Body1'
Ui-Mark
Ui-Step 'Walls 4'                          { Ui-ClickLogged 'Make card value perimeters'; Ui-SyncOr 200; Ui-Key 'ctrl+a'; Ui-Type '4'; Ui-Key 'Return' }
Ui-ExpectNew 'Make card Walls set: 4' '4 typed is set on the body'
Ui-ExpectNew 'own: Walls = 4 (body Body1)' 'the card shows 4'
Ui-ExpectNew 'Selection card section Make: ' 'the Make section''s place logged'
Section-Fits 'Make'
Ui-Mark
Ui-Step 'remove Walls'                     { Ui-ClickLogged 'Make card remove perimeters' }
Ui-ExpectNew 'Make card Walls removed' 'the remove button clears it on the body'
Ui-ExpectNew 'process Standard (component Root); own: none' 'no row: the process''s Walls again'
Ui-Mark
Ui-Step 'undo (Ctrl+Z)'                    { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'own: Walls = 4 (body Body1)' 'one undo step: 4 again'
Ui-Mark
Ui-Step 'the Solid tab'                    { Ui-ClickTab 'SOLID' }
Ui-ExpectNew 'Make card: none' 'no card on the Solid tab'
Ui-ExpectNew 'Browser Make markers: none' 'no markers on the Solid tab'

Write-Host '--- 4c. The card''s Printer and Process pickers (mitcad#1239)'
# Picker-Choose "Printer" "typed": the card's picker opened, the text typed
# in its search, Enter.
function Picker-Choose([string]$Kind, [string]$Typed, [string]$First) {
  Ui-Mark
  Ui-Step "open the $Kind picker"          { Ui-ClickLogged "Make card $($Kind.ToLower())" }
  Ui-ExpectNew "$Kind picker opened: " "the card's $Kind picker opened"
  Ui-FocusDialog "^$Kind Picker$"
  Ui-Mark
  Ui-Step "type $Typed"                    { Ui-Type $Typed }
  Ui-ExpectNew "$Kind picker search: $Typed, first $First" "$First found"
  Ui-Mark
  Ui-Step 'choose (Enter)'                 { Ui-Key 'Return' }
  Ui-ExpectNew "$Kind picker chose: " 'chosen'
  Ui-FocusMain
}
function Printer-Choose {
  Picker-Choose 'Printer' 'Bench' 'Bench'
  Ui-ExpectNew 'Make card Printer set: Bench' 'set as the design''s printer'
  Ui-ExpectNew 'printer Bench (component Root); process Slicer default (default)' 'the card shows it at once, chosen on the root'
}
Ui-StartApp 'make-tab-pickers' @('--open', $pickers, '--no-native-dialogs')
Ui-ExpectLog "Opened $workLogged/pickers.mitcad" 'the design without a printer opened'
Ui-Mark
Ui-Step 'the 3D Print tab'                 { Ui-ClickTab 'MAKE_PRINT' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_PRINT' 'the 3D Print tab shown'
Ui-Mark
Ui-Step 'select Body1 in the Browser'      { Ui-ClickLogged 'Browser Root/Bodies/Body1' }
Ui-ExpectNew 'Make card: Body1: material ' 'Body1''s card'
Ui-ExpectNew 'printer Slicer default (default); process Slicer default (default)' 'no printer and no process chosen'
Ui-ExpectNew 'Make card rows: Printer, Process, Material' 'the rows from the widest choice: Printer, Process, Material'
$printers = "$(Ui-LastLineWith 'Make card printers: ')"
if (-not $printers.Contains('Bench')) { Ui-Fail "the Printer picker lists '$printers'" }
Write-Host "ok   the Printer picker lists the printers: $printers"
Ui-ExpectNew 'Make card processes: Alpha: Coarse @Alpha | Bench: Fine @Bench' 'the library''s processes under their printers'
Printer-Choose
Ui-ExpectNew 'Make card processes: Bench: Fine @Bench | Alpha: Coarse @Alpha' 'the design''s printer''s processes first now (mitcad#1216)'
Ui-Mark
Ui-Step 'undo (Ctrl+Z)'                    { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'printer Slicer default (default); process Slicer default (default)' 'one undo step: Slicer default again'
Printer-Choose
Ui-Mark
Ui-Step 'open the Process picker'          { Ui-ClickLogged 'Make card process' }
Ui-ExpectNew 'Process picker sections: Bench 1 | Alpha 1' 'Bench''s library process first'
Ui-FocusDialog '^Process Picker$'
Ui-Mark
Ui-Step 'type @Bench'                      { Ui-Type '@Bench' }
Ui-ExpectNew 'Process picker search: @Bench, first ' 'the process for Bench found'
Ui-Mark
Ui-Step 'choose (Enter)'                   { Ui-Key 'Return' }
Ui-ExpectNew 'Process picker chose: ' 'chosen'
Ui-FocusMain
Ui-ExpectNew 'Make card Process set: Fine @Bench' 'the library''s process chosen'
Ui-ExpectNew 'printer Bench (component Root); process Fine @Bench (body Body1)' 'copied into the design and set on the body'
Ui-Mark
Ui-Step 'undo (Ctrl+Z)'                    { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'printer Bench (component Root); process Slicer default (default)' 'one undo step: the body without a process again'
Picker-Choose 'Printer' 'Printers' "Printers$ellipsis"
Ui-ExpectNew 'Make card printer manager: design/bench' 'Printers... on the design''s printer'
Ui-ExpectNew 'Printers opened' 'the Printers manager opened'
Ui-ExpectNew 'Profile selected: printer Bench (design)' 'on Bench'
Ui-Step 'close it (Escape)'                { Ui-FocusDialog '^Printers$'; Ui-Key 'Escape'; Ui-FocusMain }
if (@(Ui-NewLines | Where-Object { $_.Contains('Make card Printer set: ') }).Count -gt 0) { Ui-Fail 'Printers... changed the printer' }
Write-Host 'ok   Printers... keeps the printer'

Write-Host '--- 4d. The card''s Material picker (mitcad#1411)'
New-Item -ItemType Directory -Force (Join-Path $library 'materials') | Out-Null
Material-Item (Join-Path $library 'materials') 'shop_tpu' 'Shop TPU' 'TPU'
Ui-StartApp 'make-tab-material' @('--open', $materialDesign, '--no-native-dialogs')
Ui-ExpectLog "Opened $workLogged/project/material.mitcad" 'the box in the project opened'
Ui-Mark
Ui-Step 'the 3D Print tab'                 { Ui-ClickTab 'MAKE_PRINT' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_PRINT' 'the 3D Print tab shown'
Ui-Mark
Ui-Step 'select Body1 in the Browser'      { Ui-ClickLogged 'Browser Root/Bodies/Body1' }
Ui-ExpectNew 'Make card: Body1: material Steel (default)' 'Body1 of the design''s default'
Ui-ExpectNew 'Make card material at' 'the Material row''s place'
Ui-Mark
Ui-Step 'open the Material picker'         { Ui-ClickLogged 'Make card material' }
Ui-ExpectNew 'Material picker opened: ' 'the card''s Material picker opened'
Ui-ExpectNew 'current Default (Steel)' 'on the design''s default'
Ui-ExpectNew 'Material picker sections: This project 1 | My library 1 | Built-in ' `
  'the project''s and My library''s materials under their headings, the built-in ones after them'
Ui-FocusDialog '^Material Picker$'
Ui-Mark
Ui-Step 'type Shop TPU'                    { Ui-Type 'Shop TPU' }
Ui-ExpectNew 'Material picker search: Shop TPU, first Shop TPU' 'My library''s Shop TPU found'
Ui-Mark
Ui-Step 'choose (Enter)'                   { Ui-Key 'Return' }
Ui-ExpectNew 'Material picker chose: Shop TPU' 'Shop TPU chosen'
Ui-FocusMain
Ui-ExpectNew 'Make card material of Body1: shop_tpu' 'given to Body1'
Ui-ExpectNew 'Material shop_tpu set for 1 body(ies), appearance ' 'as Send to Slicer''s material rows give it'
Ui-ExpectNew 'Make card: Body1: material Shop TPU (body)' 'the card shows it, set on the body'
Ui-Mark
Ui-Step 'open the Material picker'         { Ui-ClickLogged 'Make card material' }
Ui-ExpectNew 'Material picker opened: ' 'opened again'
Ui-ExpectNew 'current Shop TPU' 'on Shop TPU now'
Ui-ExpectNew 'Material picker sections: This design 1 | This project 1 | Built-in ' `
  'Shop TPU copied into the design: under This design, My library has no other'
Ui-Step 'close it (Escape)'                { Ui-FocusDialog '^Material Picker$'; Ui-Key 'Escape'; Ui-FocusMain }
Ui-Mark
Ui-Step 'undo (Ctrl+Z)'                    { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Undo: Set Material of Body1' 'one undo step'
Ui-ExpectNew 'Make card: Body1: material Steel (default)' 'the design''s default again'
Ui-Mark
Ui-Step 'open the Material picker'         { Ui-ClickLogged 'Make card material' }
Ui-ExpectNew 'Material picker sections: This project 1 | My library 1 | Built-in ' `
  'the copy gone with the same step: Shop TPU in My library again'
Ui-FocusDialog '^Material Picker$'
Ui-Mark
Ui-Step 'type Edit materials'              { Ui-Type 'Edit materials' }
Ui-ExpectNew "Material picker search: Edit materials, first Edit materials$ellipsis" 'its last row, Edit materials...'
Ui-Mark
Ui-Step 'Edit materials... (Enter)'        { Ui-Key 'Return' }
Ui-ExpectNew "Make card Edit materials$ellipsis of Steel (Body1)" 'for the body''s material'
Ui-ExpectNew 'Materials opened for bodies F1.b0' 'the Materials window opened for Body1'
Ui-Step 'close it (Escape)'                { Ui-FocusDialog '^Materials$'; Ui-Key 'Escape'; Ui-FocusMain }
if (@(Ui-NewLines | Where-Object { $_.Contains('Make card material of ') }).Count -gt 0) { Ui-Fail 'Edit materials... changed the material' }
Write-Host 'ok   Edit materials... keeps the material'

Write-Host '--- 5. Floating'
Ui-StartApp 'make-tab-floating' @('--open', $design, '--chrome=floating')
# The toolbar panel shows the Design workspace's tabs; Make is a workspace
# of its own, chosen from the selector (mitcad#1990, Ui-ClickTab).
foreach ($tab in 'MAKE_PRINT', 'MAKE_LASER', 'MAKE_CNC') {
  Ui-ExpectLog "Ribbon tab $tab out of sight" "the $tab tab in the Make workspace, Floating"
}
Ui-Mark
Ui-Step 'the 3D Print tab'                 { Ui-ClickTab 'MAKE_PRINT' }
foreach ($group in 'SLICE', 'PRINTERS', 'PREPARE', 'MATERIALS', 'ANNOTATE', 'INSPECT') {
  Ui-ExpectNew "Ribbon MAKE_PRINT/$group at" "its $group group, Floating"
}
Ui-Mark
Ui-Step 'Dimension'                        { Ui-ClickLogged 'Ribbon button make.dimension' }
Ui-ExpectNew 'Command Dimension started' 'Dimension from the Floating toolbar'
Ui-Step 'cancel (Escape)'                  { Ui-Key 'Escape' }
Ui-ExpectNew 'Command Dimension cancelled' 'cancelled'

Ui-Finish "the Make workspace's tabs"
