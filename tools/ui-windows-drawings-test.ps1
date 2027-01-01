# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/browser app/files app/MainWindow.cpp core/model/src/drawing core/model-leaves/src/drawing core/model-drawing/src
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing.rs core/model/src/document/drawings.rs tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_tables.rs
# check-all sources: core/model-api/src/drawing_templates.rs
# check-all sources: app/browser/PropertySetsDialog.cpp core/model/src/document/properties.rs core/model/src/document/library_parts.rs
# check-all sources: app/framework/Ribbon.cpp app/framework/FloatingLayout.cpp app/framework/GlassCard.cpp
# check-all sources: tools/ui-windows-next-design-lib.ps1
# Input-driven Windows UI test of drawings kept in the design (mitcad#707)
# in the build VM (tools/ui-windows-lib.ps1 says how the input is posted),
# as tools/ui-drawings-test.sh does on Linux, on a 40 x 30 x 20 block
# mitcad-cli makes (Body1, F2.b0):
#   1. Create Drawing (a shortcut of the test's): its dialog (the ISO
#      template), Drawing1 in the root's Drawings folder, its sheet over
#      the 3D view: the whole of it, with the ribbon's DRAWING and DRAFTING
#      tabs (Solid and Build hidden, mitcad#1008, mitcad#6208).
#   2. Base View at a click (the front at 2:1), a projected view right of
#      it (each view's projection logged, the kernel's or the cache's,
#      mitcad#1033), a section across it and a detail of its corner,
#      each placed by a click; a break; the detail deleted (Delete) and
#      back (Ctrl+Z); a
#      second sheet (+); a dimension of the block's height picked on its
#      edges and placed by a click (phase 2).
#   3. Close Drawing (Solid and Build back, Solid shown); Extrude1 made 35
#      high in its panel (the dimension follows: 35); the drawing opened
#      again from the browser on the Build tab: the front view has grown
#      upward; Close Drawing goes back to Build (mitcad#1008).
#   4. Saved and opened again (a copy of the file: the design is open):
#      the drawing with its four views.
#   5. Export... PDF: a PDF of the two sheets; Export... DWG: an R2000
#      DWG file per sheet (mitcad#728); Add Revision: the revision
#      table and the title block show it (phase 4).
#   6. An assembly mitcad-cli makes (Component1 placed twice, Component2
#      once): a front view, a parts list of it placed by a click and a
#      balloon on Component1's second placement (phase 3). The parts list
#      selected: its panel's hint while a shown Description or Part Number
#      cell is empty (mitcad#2138; Part Number on, Description off); each
#      component's standing Part number typed in place in its Property Sets
#      (a shortcut of the test's), and the hint gone.
#   7. The front view's Scale typed (mitcad#1169): abc refused and not
#      sent, 2:3 sent, the model's scale 0.667 and the field showing 1:1.5.
#   8. Create Drawing opens with the last choice (mitcad#1218): ISO, A3,
#      first angle as the drawings before; ANSI chosen (B, third angle) and
#      a drawing created; the next Create Drawing opens with ANSI, B, third
#      angle (logged), cancelled.
#   9. Model Items (mitcad#1406) on a block mitcad-cli makes with the
#      model's annotations (its height, datum A on its top, a hole's
#      callout): a sheet of three views, Model Items (the DRAWING tab's
#      Dimensions group) applied with nothing selected: each annotation
#      drawn once, in the view that sees it; one Undo takes them all.
# One start of MitCad: the designs of 4, 6 and 9 are opened (Ctrl+O) in the
# running application.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawings-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawings'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
. (Join-Path $PSScriptRoot 'ui-windows-next-design-lib.ps1')

# Export, Add Revision and the tables' tools by keys of the test's own: in
# session 0's 1024 px window the toolbar panel folds the DRAWING tab's
# Tables and Export groups into its overflow (Ribbon more DRAWING) and
# Sheet to its name (mitcad#2082). Not F8 or F11 alone: on the sheet
# they are the drafting snap toggles' (Ortho, Tracking).
Ui-Init $App $Out $QtBin @{ 'file.create_drawing' = 'F5'; 'drawing.export_pdf' = 'Shift+F11'; 'drawing.export_dwg' = 'F12'
                            'drawing.add_revision' = 'Shift+F8'; 'drawing.parts_list' = 'F7'
                            'drawing.balloon' = 'Shift+F7'; 'view.property_sets' = 'Shift+F5' } -StepPause 0
$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$region = 'r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

$modelScript = Join-Path $work 'model.json'
$design = Join-Path $work 'block.mitcad'
Set-Content -Encoding ascii $modelScript (@'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}
]
'@ -creplace 'RECT', $region)
$made = & $cli run $modelScript --save $design
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $design)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }

# The click handled before the next one, as the Linux test's sheet_click
# syncs (mitcad#870: a fixed 300 ms before).
function Sheet-Click([double]$X, [double]$Y) { Ui-SheetClick $X $Y }

# Expect-Pick "text" "what": as Ui-ExpectNew, and when it fails, first what
# the drawing logged of its picks and the sheet's and the view's places since
# the mark, which the 40 lines Ui-Fail prints no longer reach.
function Expect-Pick([string]$Text, [string]$What) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    if (@(Ui-NewLines | Where-Object { $_.Contains($Text) }).Count -gt 0) { Write-Host "ok   $What"; return }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 6000)
  Write-Host "     waited for '$Text'; the drawing's lines since the mark:"
  foreach ($line in @(Ui-NewLines | Where-Object {
        $_ -match '^(Drawing (tool:|hint|pick|picked|click|placing|sheet origin|view 1 at|command refused)|Message band)' })) {
    Write-Host "       $line"
  }
  Ui-Fail "${What}: '$Text' not in the log since the mark"
}

# View-SheetY id: how high on the sheet (mm from its bottom edge) the middle
# of a view's box is, by the places logged last: not the window's y, as the
# sheet is fitted anew each time the drawing opens, and at another zoom when
# the room the cards leave is another.
function View-SheetY([int]$Id) {
  $at = Ui-LoggedAt "Drawing view $Id"
  $p = Ui-SheetPlace
  return [Math]::Round(($p[1] - $at[1]) / $p[2], 1)
}

# Settled "logged place": waits until the place logged last for it stays
# the same over a sync and a short wait, as the Linux test's settled (a
# panel or a tab bar just built is laid out again once; a click must not
# use the place it had before).
function Settled([string]$Text) {
  for ($i = 0; $i -lt 20; $i++) {
    $before = Ui-LastLineWith "$Text at "
    Ui-Sync
    Start-Sleep -Milliseconds 300
    $after = Ui-LastLineWith "$Text at "
    if ($after -and $before -eq $after) { return }
  }
  Ui-Fail "the place of '$Text' did not settle"
}

# Projection-Logged view bodies how: since the mark, the log's line of the
# view's projection (mitcad#1033) with its bodies and milliseconds, "how"
# being "projected exactly" or "projected from a triangulation" (the
# kernel's) or "from the cache", as the Linux test's projection_logged.
function Projection-Logged([int]$View, [int]$Bodies, [string]$How) {
  $pattern = "^Drawing projection of view ${View}: $Bodies bodies, [0-9]+\.[0-9] ms, $How$"
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    foreach ($line in @(Ui-NewLines)) {
      if ($line -cmatch $pattern) { Write-Host "ok   view ${View}'s projection logged: $Bodies bodies, $How"; return }
    }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 6000)
  Ui-Fail "no line of view ${View}'s projection ($Bodies bodies, $How) in the log"
}

# Drawing-Tool "name" "group": the drawing tool started from the ribbon's
# DRAWING tab (mitcad#1008), by its button when the tab shows it, else by
# its row in its group's menu. In session 0's 1024x768 desktop the ribbon
# collapses its right groups (Dimensions, Tables, ...) to their names
# (Ribbon::fitGroups): the drawing then logs no place for their tools, only
# the group's ("Drawing group Dimensions at x,y"), whose menu has them
# ("Ribbon menu DRAWING/DIMENSIONS: Dimension | Ordinate | Baseline"). The
# drawing logs all its places together, from "Drawing area", whenever one
# changes: the last such lines say what the tab shows now.
function Drawing-Tool([string]$Name, [string]$Group) {
  Settled "Drawing group $Group"
  $lines = @(Ui-LogLines)
  $start = -1
  for ($i = $lines.Count - 1; $i -ge 0; $i--) {
    if ($lines[$i].Contains('Drawing area ')) { $start = $i; break }
  }
  $shown = $start -ge 0 -and @($lines | Select-Object -Skip $start | Where-Object { $_.Contains("Drawing tool $Name at ") }).Count -gt 0
  if ($shown) {
    # Not $Name in the action: Ui-Step's own parameter of that name hides it.
    $button = "Drawing tool $Name"
    Settled $button
    Ui-Step $Name                           { Ui-ClickLogged $button }
    return
  }
  $path = 'DRAWING/' + $Group.ToUpperInvariant()
  Ui-Step "the $Group menu (the group shows its name only)" { Ui-ClickLogged "Drawing group $Group" }
  Ui-ExpectNew "Ribbon menu ${path}: " "the $Group group's menu"
  $menu = "$(Ui-LastLineWith "Ribbon menu ${path}: ")"
  $entries = $menu.Substring($menu.IndexOf("Ribbon menu ${path}: ") + "Ribbon menu ${path}: ".Length)
  # Its rows as the keys go through them (no separators); the drawing's Parts
  # List is "Bill of Materials (Drawing)" there (mitcad#718).
  $rows = @(Ui-RibbonMenuRows $entries | Where-Object { $_ -ne '-' })
  $row = -1
  for ($i = 0; $i -lt $rows.Count; $i++) {
    if ($rows[$i] -eq $Name -or $rows[$i].StartsWith("$Name (")) { $row = $i; break }
  }
  if ($row -lt 0) { Ui-Fail "no $Name in the $Group group's menu: $entries" }
  # Disabled rows are passed over by the keys (mitcad#2446).
  $downs = $row + 1 - (Ui-RibbonMenuSkipped $path $row)
  Ui-Step "$Name (Down x$downs, Enter)" { Ui-Key (@('Down') * $downs); Ui-Key 'Return' }
}

# Area-IsView: the drawing's area, as logged last ("Drawing area x,y WxH,
# view x,y WxH"), is the 3D view's (mitcad#1008: edge to edge), as the
# Linux test's area_is_view.
function Area-IsView {
  $line = $null
  for ($i = 0; $i -lt 20; $i++) {
    $line = Ui-LastLineWith 'Drawing area '
    if ($line -and $line -match 'Drawing area (\S+ \S+), view (\S+ \S+)' -and $Matches[1] -eq $Matches[2]) {
      Write-Host "ok   the drawing takes the whole view: $($Matches[1])"
      return
    }
    Ui-Sync
    Start-Sleep -Milliseconds 200
  }
  Ui-Fail "the drawing's area is not the view's: $line"
}

Ui-StartApp 'drawings' @('--open', $design)
Ui-ExpectLog 'block.mitcad' 'the design opened'

Write-Host '--- 1. Create Drawing'
Ui-Mark
Ui-Step 'Create Drawing (F5)'             { Ui-Key 'F5' }
Ui-ExpectNew 'Create Drawing dialog opened' 'its dialog asks for the sheet'
Ui-Step 'OK: A3, landscape, first angle'  { Ui-FocusDialog '^Create Drawing$'; Ui-Key 'Return'; Ui-FocusMain }
Ui-ExpectNew 'Create Drawing dialog: template iso, A3' 'the ISO template on its A3'
Ui-ExpectNew 'Drawing created: D1 Drawing1 in C0' "Drawing1 in the root's folder"
Ui-ExpectNew 'Drawing opened: D1 Drawing1, sheet 1 of 1' 'its sheet over the view'
Ui-ExpectNew 'Drawing area ' 'the tools laid out'
Ui-ExpectNew 'Drawing sheet view ' 'the sheet placed'
# The drawing takes the whole workspace (mitcad#1008): the ribbon's DRAWING
# tab, DRAFTING beside it (mitcad#6208), Close Drawing on it, the drawing's
# area the 3D view's.
Ui-ExpectNew 'Ribbon tabs: DRAWING, DRAFTING (shown DRAWING)' 'the DRAWING and DRAFTING tabs, DRAWING shown: Solid and Build hidden'
Ui-ExpectNew 'Ribbon button drawing.close at' 'Close Drawing on the ribbon'
Area-IsView

Write-Host '--- 2. Views'
Ui-ExpectNew 'Drawing tool: Base View' 'Base View on for the new drawing (mitcad#725)'
Ui-Mark
Ui-Step 'click the sheet at 120, 120'     { Sheet-Click 120 120 }
Ui-ExpectNew '"type":"base"' 'the base view asked for'
Ui-ExpectNew 'Drawing view 1 at' 'the front view drawn'
# Its projection logged (mitcad#1033): the kernel's, then the sheet drawn
# from the cache.
Projection-Logged 1 1 'projected exactly'
Projection-Logged 1 1 'from the cache'
Ui-ExpectNew 'Drawing tool: Projected View' 'projected views follow'
Ui-Mark
Ui-Step 'click right of it'               { Sheet-Click 215 120 }
Ui-ExpectNew '"type":"projected"' 'a projected view asked for'
Ui-ExpectNew 'Drawing view 2 at' 'the right view drawn'
# The new view projected, the front view's taken from the cache.
Projection-Logged 2 1 'projected exactly'
Projection-Logged 1 1 'from the cache'
Ui-Mark
Ui-Step 'end the tool (Esc)'              { Ui-Key 'Escape' }
Ui-ExpectNew 'Drawing tool: selection' 'back to the selection'
Ui-Mark
Drawing-Tool 'Section View' 'Create'
Ui-ExpectNew 'Drawing tool: Section View' 'the section tool is on'
Ui-Step 'the line on the view'            { Sheet-Click 120 110; Sheet-Click 120 150 }
Ui-ExpectNew 'Drawing placing view' 'the line drawn: its view is placed next'
Ui-Step 'where the section goes'          { Sheet-Click 48 120 }
Ui-ExpectNew '"type":"section"' 'the section asked for'
Ui-ExpectNew 'Drawing view 3 at' 'the section drawn'
Ui-Mark
Drawing-Tool 'Detail View' 'Create'
Ui-ExpectNew 'Drawing tool: Detail View' 'the detail tool is on'
Ui-Step 'the circle on the view'          { Sheet-Click 86 106; Sheet-Click 96 106 }
Ui-ExpectNew 'Drawing placing view' 'the circle drawn: its view is placed next'
Ui-Step 'where the detail goes'           { Sheet-Click 230 70 }
Ui-ExpectNew '"type":"detail"' 'the detail asked for'
Ui-ExpectNew 'Drawing view 4 at' 'the detail drawn'
Ui-Mark
Drawing-Tool 'Break' 'Create'
Ui-ExpectNew 'Drawing tool: Break' 'the break tool is on'
Ui-Step 'the band on the view'            { Sheet-Click 140 120; Sheet-Click 150 120 }
Ui-ExpectNew '"add_break":' 'a break asked for'
Ui-ExpectNew 'Drawing sheet drawn: 4 views' 'the front view drawn shorter'
Ui-Mark
Ui-Step 'select the detail'               { Ui-ClickLogged 'Drawing view 4' }
Ui-ExpectNew 'Drawing view 4 selected' 'the detail selected'
Ui-Step 'Delete'                          { Ui-Key 'Delete' }
Ui-ExpectNew '"cmd":"delete_drawing_view"' 'its deletion asked for'
Ui-ExpectNew 'Drawing sheet drawn: 3 views' 'the detail gone'
Ui-Mark
Ui-Step 'undo (Ctrl+Z)'                   { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Drawing sheet drawn: 4 views' 'the detail back, the drawing still open'
Ui-Mark
Ui-Step '+ (a sheet)'                     { Ui-ClickLogged 'Drawing Add Sheet' }
Ui-ExpectNew 'Drawing sheet dialog opened: ' "the new sheet's setup"
Ui-Step 'OK'                              { Ui-FocusDialog '^Add Sheet$'; Ui-Key 'Return'; Ui-FocusMain }
Ui-ExpectNew '"cmd":"add_drawing_sheet"' 'a sheet asked for'
Ui-ExpectNew 'Drawing Sheet tab 2 at' 'its tab'
Ui-Mark
Settled 'Drawing Sheet tab 1'
Ui-Step 'the first sheet again'           { Ui-ClickLogged 'Drawing Sheet tab 1' }
Ui-ExpectNew 'Drawing sheet tab pressed: 1' 'the press on its tab, as Qt finds it (mitcad#725)'
Ui-ExpectNew 'Drawing sheet 1 shown' 'the first sheet shown'
Ui-ExpectNew 'Drawing sheet drawn: 4 views' 'its four views'
if (Ui-DesignLines | Where-Object { $_.Contains('Drawing command refused') }) { Ui-Fail 'a drawing command was refused' }
# A dimension of the block's height, picked on the front view's bottom and
# top edges (y 100 and 140 on the sheet at 2:1) and placed by a click.
Ui-Mark
Drawing-Tool 'Dimension' 'Dimensions'
Ui-ExpectNew 'Drawing tool: Dimension' 'the dimension tool is on'
# A click that picks nothing is a hint, not an error (mitcad#1174): off the
# views, and on the front view away from its edges.
Ui-Mark
Ui-Step 'the empty sheet'                 { Sheet-Click 120 220 }
Ui-ExpectNew 'Message band: hint Click on a view, or on a line or a circle drawn on the sheet.' 'off the views: a hint'
Ui-Step 'the front view, off its edges'   { Sheet-Click 100 128 }
Ui-ExpectNew 'Drawing pick: nothing at' 'nothing picked on the view'
Ui-ExpectNew 'Message band: hint Nothing to pick there: ' 'a missed pick: a hint'
if (Ui-NewLines | Where-Object { $_ -match '^(Status error|Message band: error) (Click on a view|Nothing to pick)' }) {
  Ui-Fail 'a missed pick said as an error'
}
Write-Host 'ok   no missed pick said as an error'
Ui-Step 'the bottom edge'                 { Sheet-Click 95 100.5 }
Ui-ExpectNew 'Drawing picked line (1)' 'the bottom edge picked'
Ui-Step 'the top edge'                    { Sheet-Click 95 139.5 }
Ui-ExpectNew 'Drawing placing view' 'its place is clicked next'
Ui-Step 'where it goes'                   { Sheet-Click 172 120 }
Ui-ExpectNew '"type":"dimension"' 'a dimension asked for, its picks choosing its type'
Ui-ExpectNew 'Drawing annotations drawn: 1 = 20' 'drawn: the block is 20 high'
Ui-Step 'end the tool (Esc)'              { Ui-Key 'Escape' }
if (Ui-DesignLines | Where-Object { $_.Contains('Drawing command refused') }) { Ui-Fail 'a drawing command was refused' }

Write-Host '--- 3. The model changes, the drawing follows'
$before = View-SheetY 1
Ui-Mark
Ui-Step 'Close Drawing'                   { Ui-ClickLogged 'Drawing Close Drawing' }
Ui-ExpectNew 'Drawing closed' 'the 3D view again'
Ui-ExpectNew 'Ribbon tabs: START, SOLID, SURFACE, MESH, SHEET PARTS, ASSEMBLY, BUILD, SIMULATE_STATIC, SIMULATE_MODAL, SIMULATE_BUCKLING, SIMULATE_THERMAL, SIMULATE_THERMAL_STRESS, SIMULATE_NONLINEAR, SIMULATE_FATIGUE, SIMULATE_DROP, SIMULATE_VIBRATION, SIMULATE_TOPOLOGY, SIMULATE_PRINT_STRENGTH, SIMULATE_AERODYNAMICS, SIMULATE_PROPELLER, SIMULATE_WIND_TURBINE, SIMULATE_FAN, SIMULATE_PUMP, SIMULATE_AIRFLOW, MAKE_PRINT, MAKE_LASER, MAKE_SAW, MAKE_CNC, MANAGE (shown SOLID)' "the model's tabs back, the one it was opened from shown"
Ui-Mark
Ui-Step 'edit Extrude1 (double-click)'    { Ui-DoubleClickLogged 'Timeline Extrude1' }
Ui-ExpectNew ' with Extrude' 'editing Extrude1'
Ui-Step 'distance 35'                     { Ui-TypeIn 'Panel Extrude input distance' '35' }
Ui-WaitIdle
Ui-Step 'OK (Enter)'                      { Ui-Key 'Return' }
Ui-ExpectNew 'Edited F' 'Extrude1 edited'
# Opened from the Build tab, the drawing closes back to it (mitcad#1008).
Ui-Mark
Ui-Step 'the Build tab'                   { Ui-ClickTab 'BUILD' }
Ui-ExpectNew 'Ribbon BUILD/PLACE at' 'the Build tab shown'
Ui-Mark
Ui-Step 'open Drawing1 (double-click)'    { Ui-DoubleClickLogged 'Browser Root/Drawings/Drawing1' }
Ui-ExpectNew 'Drawing opened: D1 Drawing1, sheet 1 of 2' 'the drawing opened again'
Ui-ExpectNew 'Ribbon tabs: DRAWING, DRAFTING (shown DRAWING)' 'the DRAWING and DRAFTING tabs, DRAWING shown'
Ui-ExpectNew 'Drawing sheet drawn: 4 views' 'its four views'
Ui-ExpectNew 'Drawing view 1 at' 'the front view placed'
# 20 mm high to 35 at 2:1, its bottom edge in place: the middle 15 mm up the
# sheet, less what the pixels round.
Ui-Sync
$after = View-SheetY 1
if ($after - $before -lt 10) { Ui-Fail "the front view did not grow upward ($before -> $after mm up the sheet)" }
Write-Host "ok   the front view grew upward ($before -> $after mm up the sheet)"
Ui-ExpectNew '1 = 35' 'the dimension follows the block: 35 high'

Write-Host '--- 4. Saved and opened again'
Ui-Mark
Ui-Step 'back to the model'               { Ui-ClickLogged 'Drawing Close Drawing' }
Ui-ExpectNew 'Drawing closed' 'closed'
Ui-ExpectNew 'Ribbon tabs: START, SOLID, SURFACE, MESH, SHEET PARTS, ASSEMBLY, BUILD, SIMULATE_STATIC, SIMULATE_MODAL, SIMULATE_BUCKLING, SIMULATE_THERMAL, SIMULATE_THERMAL_STRESS, SIMULATE_NONLINEAR, SIMULATE_FATIGUE, SIMULATE_DROP, SIMULATE_VIBRATION, SIMULATE_TOPOLOGY, SIMULATE_PRINT_STRENGTH, SIMULATE_AERODYNAMICS, SIMULATE_PROPELLER, SIMULATE_WIND_TURBINE, SIMULATE_FAN, SIMULATE_PUMP, SIMULATE_AIRFLOW, MAKE_PRINT, MAKE_LASER, MAKE_SAW, MAKE_CNC, MANAGE (shown BUILD)' 'back on the Build tab it was opened from'
Ui-Step 'save (Ctrl+S)'                   { Ui-Key 'ctrl+s' }
Ui-ExpectNew 'Saved ' 'saved'
if (-not (Select-String -Path $design -Pattern '"drawings"' -Quiet)) { Ui-Fail 'the design file has no drawings' }
$again = Join-Path $work 'block-again.mitcad'
Copy-Item $design $again
Ui-OpenNext $again
Ui-Mark
Ui-Step 'open Drawing1 (double-click)'    { Ui-DoubleClickLogged 'Browser Root/Drawings/Drawing1' }
Ui-ExpectNew 'Drawing opened: D1 Drawing1, sheet 1 of 2' 'the drawing opened'
Ui-ExpectNew 'Drawing sheet drawn: 4 views' 'its four views kept'

Write-Host '--- 5. Export a PDF'
$pdf = Join-Path $work 'drawing.pdf'
Ui-Mark
Ui-Step 'Export PDF... (Shift+F11)'         { Ui-Key 'shift+F11' }
Ui-FocusDialog '^Export Drawing$'
Ui-Step 'the path'                        { Ui-Key 'ctrl+a'; Ui-Type $pdf; Ui-Key 'Return' }
Ui-FocusMain
Ui-ExpectNew ': drawing Drawing1, 2 sheets' 'the PDF written, a page per sheet' 30
if (-not (Test-Path $pdf)) { Ui-Fail 'no PDF file' }
$head = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($pdf)[0..4])
if ($head -ne '%PDF-') { Ui-Fail "$pdf is no PDF" }
Write-Host "ok   $pdf is a PDF"
Write-Host '--- 5b. Export a DWG (mitcad#728)'
$dwg = Join-Path $work 'drawing.dwg'
Ui-Mark
Ui-Step 'Export DWG... (F12)'               { Ui-Key 'F12' }
Ui-FocusDialog '^Export Drawing$'
Ui-Step 'the path'                        { Ui-Key 'ctrl+a'; Ui-Type $dwg; Ui-Key 'Return' }
Ui-FocusMain
Ui-ExpectNew ': drawing Drawing1, 2 sheets' 'the DWG written, a file per sheet' 30
if (-not (Test-Path $dwg)) { Ui-Fail 'no DWG file' }
$head = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($dwg)[0..5])
if ($head -ne 'AC1015') { Ui-Fail "$dwg is no R2000 DWG" }
if (-not (Test-Path (Join-Path $work 'drawing-2.dwg'))) { Ui-Fail 'no DWG file of the second sheet' }
Write-Host "ok   $dwg is an R2000 DWG, a file per sheet"
Ui-Mark
Ui-Step 'Add Revision (Shift+F8)'         { Ui-Key 'shift+F8' }
Ui-ExpectNew 'Drawing revision dialog opened: Add Revision' 'its dialog'
Ui-Step 'its description'                 { Ui-FocusDialog '^Add Revision$'; Ui-Type 'First release'; Ui-Key 'Return'; Ui-FocusMain }
Ui-ExpectNew 'Drawing revisions: A First release' 'the revision table has it'
Ui-ExpectNew 'REV=A' 'the title block shows the latest revision'
if (Ui-DesignLines | Where-Object { $_.Contains('Drawing command refused') }) { Ui-Fail 'a drawing command was refused' }
Ui-Mark
Settled 'Drawing Close Drawing'
Ui-Step 'Close Drawing'                   { Ui-ClickLogged 'Drawing Close Drawing' }
Ui-ExpectNew 'Drawing closed' 'the 3D view again'

Write-Host '--- 6. A parts list and a balloon on an assembly'
# Component1 (30 x 20 x 5) at the origin and 40 along X, Component2
# (10 x 10 x 10) at y 30. The front view at 2:1, the scale that fits it on
# the A3, with its middle at 120, 120: x 0..70 at 50..190, z 0..10 at
# 110..130 on the sheet, Component1:2 at 130..190 and 110..120.
$assemblyScript = Join-Path $work 'assembly.json'
$assembly = Join-Path $work 'assembly.mitcad'
Set-Content -Encoding ascii $assemblyScript (@'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_component"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 30], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_component"}},
  {"cmd": "copy_occurrence", "occurrence": "Component1:1", "transform": {"translation": [40, 0, 0]}}
]
'@ -creplace 'RECT', $region)
$made = & $cli run $assemblyScript --save $assembly
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $assembly)) { Ui-Fail "mitcad-cli (the assembly): $($made -join ' / ')" }
Ui-OpenNext $assembly
Ui-Mark
Ui-Step 'Create Drawing (F5)'             { Ui-Key 'F5' }
Ui-ExpectNew 'Create Drawing dialog opened' 'its dialog'
Ui-Step 'OK'                              { Ui-FocusDialog '^Create Drawing$'; Ui-Key 'Return'; Ui-FocusMain }
Ui-ExpectNew 'Drawing opened: D1 Drawing1, sheet 1 of 1' 'its sheet over the view'
Ui-ExpectNew 'Drawing area ' "the drawing's places laid out"
Ui-ExpectNew 'Drawing sheet view ' 'the sheet placed'
Ui-ExpectNew 'Drawing tool: Base View' 'Base View on for the new drawing (mitcad#725)'
Ui-Mark
Ui-Step 'click the sheet at 120, 120'     { Sheet-Click 120 120 }
Ui-ExpectNew 'Drawing view 1 at' 'the front view drawn'
Ui-ExpectNew 'Drawing tool: Projected View' 'projected views follow'
Ui-Mark
Ui-Step 'end the tool (Esc)'              { Ui-Key 'Escape' }
Ui-ExpectNew 'Drawing tool: selection' 'back to the selection'
Ui-Mark
Ui-Step 'Bill of Materials (F7)'           { Ui-Key 'F7' }
Ui-ExpectNew 'Drawing tool: Bill of Materials' 'the parts list tool is on'
# Its balloons off (on by default, mitcad#725): the balloon by hand below.
Ui-ExpectNew 'Drawing panel drawingOption_balloons at' 'its Balloons option'
Settled 'Drawing panel drawingOption_balloons'
Ui-Step 'Balloons off'                    { Ui-ClickLogged 'Drawing panel drawingOption_balloons' }
Ui-ExpectNew 'Drawing option balloons: off' 'no balloons'
Ui-Step 'the front view'                  { Ui-ClickLogged 'Drawing view 1' }
Ui-ExpectNew 'Drawing placing view' 'its place is clicked next'
Ui-Step 'where the list goes'             { Sheet-Click 150 190 }
Ui-ExpectNew '"type":"parts_list"' 'a parts list asked for'
Ui-ExpectNew '1 = 1 Component1 x2; 2 Component2 x1' 'sorted, numbered and counted'
Ui-Mark
Ui-Step 'Balloon (Shift+F7)'              { Ui-Key 'shift+F7' }
Ui-ExpectNew 'Drawing tool: Balloon' 'the balloon tool is on'
Ui-Step "Component1:2's right side"       { Sheet-Click 189.8 115 }
Expect-Pick 'Drawing picked line (1)' 'its edge picked'
Ui-ExpectNew 'Drawing placing view' 'its place is clicked next'
Ui-Step 'where the balloon goes'          { Sheet-Click 175 150 }
Ui-ExpectNew '"type":"balloon"' 'a balloon asked for'
Ui-ExpectNew '| 2 = 1' "the balloon shows Component1's number"
Ui-Step 'end the tool (Esc)'              { Ui-Key 'Escape' }
if (Ui-DesignLines | Where-Object { $_.Contains('Drawing command refused') }) { Ui-Fail 'a drawing command was refused' }

Write-Host '--- 6b. The parts list''s Part Number from Property Sets and the panel''s hint (mitcad#2138)'
# The hint's end: "Drawing table hint: Set Part number and Description in a
# component's Property Sets... (its Browser menu). (empty ...)", its ellipsis
# one character (this script stays ASCII).
$hint = '(its Browser menu).'
# The parts list is still selected from its placing (the balloon tool left
# the selection as it was): Esc clears it, so that the click below selects
# it anew (mitcad#2248).
Ui-Mark
Ui-Step 'clear the selection (Esc)'       { Ui-Key 'Escape' }
Ui-ExpectNew 'Drawing selection cleared' 'nothing selected'
Ui-Mark
Settled 'Drawing annotation 1'
Ui-Step 'select the parts list'           { Ui-ClickLogged 'Drawing annotation 1' }
Ui-ExpectNew 'Drawing annotation 1 selected' 'the parts list selected'
Ui-ExpectNew "$hint (empty description)" 'the hint: its Description cells are empty'
Ui-Mark
Settled 'Drawing panel drawingTableColumn_part_number'
Ui-Step 'Part Number on'                  { Ui-ClickLogged 'Drawing panel drawingTableColumn_part_number' }
Ui-ExpectNew "$hint (empty part_number, description)" 'the Part Number cells empty too'
Ui-Mark
Settled 'Drawing panel drawingTableColumn_description'
Ui-Step 'Description off'                 { Ui-ClickLogged 'Drawing panel drawingTableColumn_description' }
Ui-ExpectNew "$hint (empty part_number)" 'only the shown columns count'
Ui-Step 'Esc'                             { Ui-Key 'Escape' }
Ui-Mark
Ui-Step 'Close Drawing'                   { Ui-ClickLogged 'Drawing Close Drawing' }
Ui-ExpectNew 'Drawing closed' 'the 3D view again'
# Type-PartNumber occurrence number: the component's standing Part number
# row (found by typing its name, F2) typed in place in its Property Sets.
function Type-PartNumber([string]$Occurrence, [string]$Number) {
  Ui-FocusMain
  Ui-Mark
  Ui-Step "select $Occurrence"            { Ui-ClickLogged "Browser Root/$Occurrence" }
  Ui-Step 'Property Sets (Shift+F5)'      { Ui-Key 'shift+F5' }
  Ui-ExpectNew 'Property sets row: component Identity/Part number =  ()' 'its standing Part number row, empty'
  Ui-FocusDialog '^Property Sets of '
  # The list's type-ahead (400 ms in Qt) ends before the next name.
  Start-Sleep -Milliseconds 800
  Ui-Step 'go to Part number (type its name)' { Ui-Type 'Part' }
  Ui-Step 'edit (F2)'                     { Ui-Key 'F2' }
  Ui-ExpectNew 'Editing property component Identity/Part number' 'the standing row in edit'
  Ui-Step "$Number (Enter)"               { Ui-Key 'ctrl+a'; Ui-Type $Number; Ui-Key 'Return' }
  Ui-ExpectNew "Property component Identity/Part number set: $Number" 'the Part number typed in place'
  Ui-Step 'close (Esc)'                   { Ui-Key 'Escape' }
}
Type-PartNumber 'Component1:1' 'PN-100'
Type-PartNumber 'Component2:1' 'PN-200'
Ui-FocusMain
Ui-Mark
Ui-Step 'open Drawing1 (double-click)'    { Ui-DoubleClickLogged 'Browser Root/Drawings/Drawing1' }
Ui-ExpectNew 'Drawing opened: D1 Drawing1, sheet 1 of 1' 'the drawing opened again'
Ui-ExpectNew 'Drawing sheet view ' 'the sheet placed'
Ui-Mark
Settled 'Drawing annotation 1'
Ui-Step 'select the parts list'           { Ui-ClickLogged 'Drawing annotation 1' }
Ui-ExpectNew 'Drawing annotation 1 selected' 'the parts list selected'
Ui-ExpectNew 'Drawing table hint: none' 'every Part Number cell filled from Property Sets: no hint'
Ui-Step 'Esc'                             { Ui-Key 'Escape' }
if (Ui-DesignLines | Where-Object { $_.Contains('Drawing command refused') }) { Ui-Fail 'a drawing command was refused' }

Write-Host '--- 7. Any scale typed in the view''s Scale (mitcad#1169)'
Ui-Mark
Ui-Step 'select the front view'           { Ui-ClickLogged 'Drawing view 1' }
Ui-ExpectNew 'Drawing view 1 selected' 'the front view selected'
Ui-ExpectNew 'Drawing panel drawingViewScale at' 'its Scale in its panel'
Settled 'Drawing panel drawingViewScale'
Ui-Mark
Ui-Step 'Scale: abc'                      { Ui-TypeIn 'Drawing panel drawingViewScale' 'abc'; Ui-Key 'Return' }
Ui-ExpectNew 'Drawing scale refused: abc' 'not a scale: refused'
Ui-Sync
if (Ui-NewLines | Where-Object { $_.Contains('"cmd":"edit_drawing_view"') }) { Ui-Fail 'abc was sent to the model' }
Write-Host 'ok   abc not sent'
Ui-Mark
Ui-Step 'Scale: 2:3'                      { Ui-TypeIn 'Drawing panel drawingViewScale' '2:3'; Ui-Key 'Return' }
Ui-ExpectNew '"scale":"2:3"' 'two thirds asked for'
# The model keeps 0.667; the field shows it as drawings write scales, 1:X
# or X:1 (ISO 5455): 1:1.5.
Ui-ExpectNew 'Drawing view 1 scale: 1:1.5 (0.667)' "the model's scale, shown as 1:1.5"
if (Ui-DesignLines | Where-Object { $_.Contains('Drawing command refused') }) { Ui-Fail 'a drawing command was refused' }

Write-Host '--- 8. Create Drawing opens with the last choice (mitcad#1218)'
Ui-Mark
Settled 'Drawing Close Drawing'
Ui-Step 'Close Drawing'                   { Ui-ClickLogged 'Drawing Close Drawing' }
Ui-ExpectNew 'Drawing closed' 'the 3D view again'
Ui-Mark
Ui-Step 'Create Drawing (F5)'             { Ui-Key 'F5' }
Ui-ExpectNew 'Create Drawing dialog starts with template iso, A3, landscape, first_angle (the last choice)' 'the last drawing''s choice'
Ui-ExpectNew 'Create Drawing dialog opened' 'its dialog'
Ui-Step 'Template: ANSI (Alt+T, Home, Down), OK' {
  Ui-FocusDialog '^Create Drawing$'
  Ui-Key 'alt+t'
  Ui-Key 'Home'
  Ui-Key 'Down'
  Ui-Key 'Return'
  Ui-FocusMain
}
Ui-ExpectNew 'Create Drawing dialog: template ansi, ANSI_B, third_angle' 'the ANSI template on its B, third angle'
Ui-ExpectNew 'Drawing created: D2' 'the drawing made'
Ui-ExpectNew 'Create Drawing choice kept: template ansi, ANSI_B, landscape, third_angle' 'the choice kept'
Ui-ExpectNew 'Drawing tool: Base View' 'Base View on for the new drawing'
Ui-Mark
Ui-Step 'end the tool (Esc)'              { Ui-Key 'Escape' }
Ui-ExpectNew 'Drawing tool: selection' 'back to the selection'
Settled 'Drawing Close Drawing'
Ui-Step 'Close Drawing'                   { Ui-ClickLogged 'Drawing Close Drawing' }
Ui-ExpectNew 'Drawing closed' 'the 3D view again'
Ui-Mark
Ui-Step 'Create Drawing again (F5)'       { Ui-Key 'F5' }
Ui-ExpectNew 'Create Drawing dialog starts with template ansi, ANSI_B, landscape, third_angle (the last choice)' 'it opens with ANSI, B, third angle'
Ui-ExpectNew 'Create Drawing dialog opened' 'its dialog'
Ui-Step 'Cancel (Esc)'                    { Ui-FocusDialog '^Create Drawing$'; Ui-Key 'Escape'; Ui-FocusMain }
Ui-ExpectNew 'Create Drawing cancelled' 'nothing made'

Write-Host '--- 9. Model Items on a sheet of three views (mitcad#1406)'
# A 40 x 30 x 20 block with a 6.6 mm hole from its top at (20, 15), and the
# model's annotations: its height (Offset1), datum A on its top and the
# hole's callout.
$itemsScript = Join-Path $work 'items.json'
$items = Join-Path $work 'items.mitcad'
Set-Content -Encoding ascii $itemsScript (@'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "hole",
    "placement": {"type": "face", "body": "F2.b0", "face": "F2:end(RECT)", "points": [[20, 15, 20]]},
    "diameter": 6.6, "extent": {"type": "distance", "depth": 10}}},
  {"cmd": "add_annotation", "name": "Offset1", "kind": "offset",
    "a": {"body": "F2.b0", "face": "F2:end(RECT)"}, "b": {"body": "F2.b0", "face": "F2:start(RECT)"}},
  {"cmd": "add_annotation", "name": "DatumA", "letter": "A", "a": {"body": "F2.b0", "face": "F2:end(RECT)"}},
  {"cmd": "add_annotation", "name": "HoleCallout1", "kind": "hole_callout",
    "a": {"body": "F2.b0", "face": "F3:hole0.wall"}, "at": [20, 18.3, 20]}
]
'@ -creplace 'RECT', $region)
$made = & $cli run $itemsScript --save $items
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $items)) { Ui-Fail "mitcad-cli (the annotated block): $($made -join ' / ')" }
Ui-OpenNext $items
Ui-Mark
Ui-Step 'Create Drawing (F5)'             { Ui-Key 'F5' }
Ui-ExpectNew 'Create Drawing dialog opened' 'its dialog'
Ui-Step 'OK'                              { Ui-FocusDialog '^Create Drawing$'; Ui-Key 'Return'; Ui-FocusMain }
Ui-ExpectNew 'Drawing opened: D1 Drawing1, sheet 1 of 1' 'its sheet over the view'
Ui-ExpectNew 'Drawing model items: none' 'nothing of the model''s yet'
Ui-ExpectNew 'Drawing tool: Base View' 'Base View on'
Ui-ExpectNew 'Drawing sheet view ' 'the sheet placed'
Ui-Mark
Ui-Step 'the front view at 120, 120'      { Sheet-Click 120 120 }
Ui-ExpectNew 'Drawing view 1 at' 'the front view drawn'
Ui-ExpectNew 'Drawing tool: Projected View' 'projected views follow'
Ui-Step 'a view beside it'                { Sheet-Click 215 120 }
Ui-ExpectNew 'Drawing view 2 at' 'the side view drawn'
Ui-Step 'a view above it'                 { Sheet-Click 120 200 }
Ui-ExpectNew 'Drawing view 3 at' 'the view from above or below drawn'
Ui-Mark
Ui-Step 'end the tool (Esc)'              { Ui-Key 'Escape' }
Ui-ExpectNew 'Drawing tool: selection' 'back to the selection'
Ui-Mark
Drawing-Tool 'Model Items' 'Dimensions'
Ui-ExpectNew 'Drawing tool: Model Items' 'the Model Items tool is on'
Ui-ExpectNew 'Drawing panel drawingOption_model_annotations at' 'its Model Annotations check box'
Ui-ExpectNew 'Drawing panel drawingToolApply at' 'its Apply'
Settled 'Drawing panel drawingToolApply'
Ui-Mark
Ui-Step 'Apply (nothing selected)'        { Ui-ClickLogged 'Drawing panel drawingToolApply' }
Ui-ExpectNew 'Drawing Model Items on all views' 'on all the sheet''s views'
Ui-ExpectNew '"cmd":"drawing_model_items"' 'one command asked for'
Ui-ExpectNew 'Drawing model items: ' 'the model''s annotations drawn'
Ui-Sync
$drawnItems = "$(Ui-LastLineWith 'Drawing model items: ')"
foreach ($name in @('Offset1', 'DatumA', 'HoleCallout1')) {
  $count = ([regex]::Matches($drawnItems, "$name in view [0-9]+")).Count
  if ($count -ne 1) { Ui-Fail "$name is drawn $count times: $drawnItems" }
}
if ($drawnItems -notmatch 'DatumA in view 3' -or $drawnItems -notmatch 'HoleCallout1 in view 3' -or
    $drawnItems -notmatch 'Offset1 in view [12]') {
  Ui-Fail "not each in the view that sees it: $drawnItems"
}
Write-Host 'ok   each of the model''s annotations drawn once, in the view that sees it'
Ui-Mark
Ui-Step 'undo (Ctrl+Z)'                   { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Drawing model items: none' 'Model Items undone in one step'
if (Ui-DesignLines | Where-Object { $_.Contains('Drawing command refused') }) { Ui-Fail 'a drawing command was refused' }

if (Ui-DesignLines | Where-Object { $_.Contains('Recompute failed') }) { Ui-Fail 'a recompute failed' }
Ui-Finish 'UI Windows drawings test'
