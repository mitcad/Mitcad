# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMake.cpp app/MainWindow.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp core/model-api/src/exchange.rs tools/cli
# check-all sources: core/model-api/src/cut_sheets.rs core/model-drawing/src/cut_sheet.rs
# check-all sources: core/model-drawing/src/face_outline.rs
# Input-driven Windows UI test of Export Face as DXF... with nothing
# selected (mitcad#1963, GitHub mitcad/Mitcad#408) in the build VM
# (tools/ui-windows-lib.ps1 says how the input is posted), as
# tools/ui-export-face-panel-test.sh on Linux:
#   1. A design (mitcad-cli): a 60 x 40 x 5 plate (Box1 F1, Body1) and a
#      ring beside it (mitcad#4263, GitHub mitcad/Mitcad#1478: Sketch1 F2
#      with circles of 100 and 90 mm on one centre, the ring between them
#      extruded 10 mm, Extrude1 F3, Body2).
#   2. Export Face as DXF... (the test's shortcut) with nothing selected
#      opens its panel with a Face input instead of only a hint in the
#      status bar; Escape cancels it.
#   3. Opened again, the plate's top picked in the panel and Export
#      (Enter): the file dialog, and the plate's outline written from that
#      face.
#   4. The ring's top from the Laser tab, picked in the panel and selected
#      first: each file holds the 100 mm circle on CUT_OUTER and the 90 mm
#      one on CUT_INNER, 100 x 100 from the origin, and the log line says 1
#      outer and 1 inner loops; the command sent is logged. Selected first
#      with Select Only Faces on (the test's F8), so that the click takes
#      the face, not a rim; the planar face selected first opens the panel
#      with it (mitcad#5281, Outline at Body along the face), and Export
#      writes it.
#   5. This face only (mitcad#5281): the ring's top selected again, the
#      panel's Outline set to This face only: the command sent has
#      "outline":"face", the log line says the face alone, and the file
#      holds the face's own circles, its hole on CUT_INNER.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-export-face-panel-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-export-face-panel'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{ 'make.export_face_dxf' = 'F7'; 'view.selection_filter_only_faces' = 'F8' } -StepPause 0
$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$script = Join-Path $work 'plate.json'
$design = Join-Path $work 'plate.mitcad'
Set-Content -Encoding ascii $script @'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 60, "width": 40, "height": 5, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F2", "center": [150, 20], "diameter": 100},
  {"cmd": "sketch.add_circle", "sketch": "F2", "center": [150, 20], "diameter": 90},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
'@
$made = & $cli run $script --save $design
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $design)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }
# The command's name ends in an ellipsis, as the log writes it.
$name = 'Export Face as DXF' + [string][char]0x2026
$dxf = Join-Path $work 'face.dxf'
$workLogged = $work -replace '\\', '/'
$ringTop = 'F3.b0/F3:end(r{c1})'

# The file's circles, "<layer> <radius> <x> <y>" each, sorted, and then how
# many entities lie on the cutting layers, joined by "; ".
function Ring-Circles([string]$Path) {
  $invariant = [Globalization.CultureInfo]::InvariantCulture
  $lines = @(Get-Content -LiteralPath $Path)
  $found = @()
  $cut = 0
  $type = ''
  $layer = ''
  $r = 0.0
  $cx = 0.0
  $cy = 0.0
  for ($i = 0; $i + 1 -lt $lines.Count; $i += 2) {
    $code = [int]$lines[$i].Trim()
    $v = $lines[$i + 1].Trim()
    if ($code -eq 0) {
      if ($type -eq 'CIRCLE') { $found += [string]::Format($invariant, '{0} {1:G6} {2:G6} {3:G6}', $layer, $r, $cx, $cy) }
      $type = $v
      $layer = ''
    } elseif ($code -eq 8) {
      $layer = $v
      if ($v -eq 'CUT_OUTER' -or $v -eq 'CUT_INNER') { $cut++ }
    } elseif ($code -eq 10) {
      $cx = [double]::Parse($v, $invariant)
    } elseif ($code -eq 20) {
      $cy = [double]::Parse($v, $invariant)
    } elseif ($code -eq 40) {
      $r = [double]::Parse($v, $invariant)
    }
  }
  return ((@($found | Sort-Object) + "cut entities $cut") -join '; ')
}

# The ring's two circles alone, on their layers.
function Expect-Ring([string]$Path, [string]$What) {
  if (-not (Test-Path $Path)) { Ui-Fail "${What}: no face DXF" }
  $found = Ring-Circles $Path
  $expected = 'CUT_INNER 45 50 50; CUT_OUTER 50 50 50; cut entities 2'
  if ($found -ne $expected) {
    Ui-Fail "${What}: the DXF holds $found, not the 100 mm circle on CUT_OUTER and the 90 mm one on CUT_INNER"
  }
  Write-Host "ok   ${What}: the 100 mm circle on CUT_OUTER, the 90 mm one on CUT_INNER, 100 x 100 from the origin"
}

function Save-Path([string]$Path) {
  Ui-Step "type $Path" {
    Ui-FocusDialog 'Export Face as DXF'
    Ui-Key 'ctrl+a'
    Ui-Type $Path
    Start-Sleep -Milliseconds 300
    Ui-Key 'Return'
    Ui-FocusMain
  }
}

Ui-StartApp 'export-face-panel' @('--open', $design)
Ui-ExpectLog 'plate.mitcad' 'the design opened'
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Start-Sleep -Milliseconds 800

Write-Host '--- Nothing selected: the panel with its Face input'
Ui-Mark
Ui-Step 'Export Face as DXF (F7)'        { Ui-Key 'F7' }
Ui-ExpectNew 'Export Face as DXF: no planar face selected, the panel opens' 'no face selected'
Ui-ExpectNew "Command $name started" 'the panel opened'
Ui-ExpectNew "Panel $name input face at" 'the panel has the Face input'
Ui-ExpectNew 'Pick face F1.b0/F1:top' 'the input takes the plate''s top'
if (@(Ui-NewLines | Where-Object { $_.Contains(': dxf outline of ') }).Count -gt 0) {
  Ui-Fail 'written without a face'
}
Ui-Step 'cancel (Escape)'                { Ui-Key 'Escape' }
Ui-ExpectNew "Command $name cancelled" 'cancelled'

Write-Host '--- The top picked in the panel and written'
Ui-Mark
Ui-Step 'Export Face as DXF (F7)'        { Ui-Key 'F7' }
Ui-ExpectNew "Command $name started" 'the panel opened again'
Ui-Step 'click the plate''s top'         { Ui-ClickPick 'face F1.b0/F1:top' }
Ui-ExpectNew "$name Face: 1 face" 'the top picked'
Ui-Step 'Export (Enter)'                 { Ui-Key 'Return' }
Ui-Step "type $dxf" {
  Ui-FocusDialog 'Export Face as DXF'
  Ui-Key 'ctrl+a'
  Ui-Type $dxf
  Start-Sleep -Milliseconds 300
  Ui-Key 'Return'
  Ui-FocusMain
}
Ui-ExpectNew ': dxf outline of Body1 along F1:top' 'the plate''s outline written' 30
Ui-ExpectNew "Done $name" 'the panel closed'
if (-not (Test-Path $dxf)) { Ui-Fail 'no face DXF' }
if (-not (Select-String -Path $dxf -Pattern 'CUT_OUTER' -SimpleMatch -Quiet)) { Ui-Fail 'no outer outline in the DXF' }
Write-Host 'ok   the DXF holds the outer outline'

Write-Host '--- The ring''s top picked in the panel from the Laser tab (mitcad#4263)'
Ui-Mark
Ui-Step 'the Laser tab'                  { Ui-ClickTab 'MAKE_LASER' }
Ui-ExpectNew 'Ribbon tab shown: MAKE_LASER' 'the Laser tab shown'
Ui-Mark
Ui-Step 'Export Face as DXF...'          { Ui-ClickLogged 'Ribbon button make.export_face_dxf' }
Ui-ExpectNew "Command $name started" 'the panel opened from the Laser tab'
Ui-ExpectNew "Pick face $ringTop" 'the input takes the ring''s top'
Ui-Step 'click the ring''s top'          { Ui-ClickPick "face $ringTop" }
Ui-ExpectNew "$name Face: 1 face" 'the ring''s top picked'
Ui-Step 'Export (Enter)'                 { Ui-Key 'Return' }
Save-Path (Join-Path $work 'ring-panel.dxf')
Ui-ExpectNew 'Export Face as DXF command: {"body":"F3.b0","cmd":"export_face_dxf","face":"F3:end(r{c1})"' 'the command sent for the ring''s top' 30
$sent = @(Ui-NewLines | Where-Object { $_.Contains('Export Face as DXF command: ') }) | Select-Object -Last 1
if ("$sent".Contains('"occurrence"')) { Ui-Fail "an occurrence sent for a body of the design itself: $sent" }
Ui-ExpectNew "Exported $workLogged/ring-panel.dxf: dxf outline of " 'the ring''s outline written' 30
Ui-ExpectNew 'along F3:end(r{c1}), 1 outer and 1 inner loops, 100 x 100 mm' 'one outer and one inner loop' 30
Ui-ExpectNew "Done $name" 'the panel closed'
Expect-Ring (Join-Path $work 'ring-panel.dxf') 'the ring''s top through the panel'

Write-Host '--- The ring''s top selected first, from the Laser tab''s button'
# Faces only: the 5 mm wide top's pick place lies near its rims, where the
# selection would otherwise take the rim's edge.
Ui-Mark
Ui-Step 'Select Only Faces (F8)'         { Ui-Key 'F8' }
Ui-ExpectNew 'Selection filters: only Faces' 'faces only'
Ui-Mark
Ui-Step 'select the ring''s top'         { Ui-ClickPick "face $ringTop" }
Ui-ExpectNew 'Selected: 1 face' 'the ring''s top selected'
Ui-Mark
Ui-Step 'Export Face as DXF...'          { Ui-ClickLogged 'Ribbon button make.export_face_dxf' }
Ui-ExpectNew 'Export Face as DXF: a planar face selected, the panel opens with it' 'the panel, not written at once'
Ui-ExpectNew "Command $name started" 'the panel opened with the face'
Ui-Step 'Export (Enter)'                 { Ui-Key 'Return' }
Save-Path (Join-Path $work 'ring-selected.dxf')
Ui-ExpectNew "Exported $workLogged/ring-selected.dxf: dxf outline of " 'written from the Laser tab''s panel' 30
Ui-ExpectNew 'along F3:end(r{c1}), 1 outer and 1 inner loops, 100 x 100 mm' 'one outer and one inner loop' 30
Ui-ExpectNew "Done $name" 'the panel closed'
Expect-Ring (Join-Path $work 'ring-selected.dxf') 'the ring''s top selected first'
Ui-Step 'clear the selection (Escape)'   { Ui-Key 'Escape' }

Write-Host '--- This face only of the selected ring''s top (mitcad#5281)'
Ui-Mark
Ui-Step 'select the ring''s top'         { Ui-ClickPick "face $ringTop" }
Ui-ExpectNew 'Selected: 1 face' 'the ring''s top selected again'
Ui-Mark
Ui-Step 'Export Face as DXF...'          { Ui-ClickLogged 'Ribbon button make.export_face_dxf' }
Ui-ExpectNew "Command $name started" 'the panel opened with the face again'
# The place's name made here: in Ui-Step's action, $name is Ui-Step's own
# $Name (the step's words; PowerShell's names ignore case).
$outlineInput = "Panel $name input outline"
Ui-Step 'This face only (wheel)'         { Ui-WheelLogged $outlineInput -1 }
Ui-ExpectNew 'Outline = This face only' 'This face only chosen'
Ui-Step 'Export (Enter)'                 { Ui-Key 'Return' }
Save-Path (Join-Path $work 'ring-alone.dxf')
Ui-ExpectNew 'Export Face as DXF command: {"body":"F3.b0","cmd":"export_face_dxf","face":"F3:end(r{c1})","outline":"face"' 'the command sent with the face''s own outline' 30
Ui-ExpectNew "Exported $workLogged/ring-alone.dxf: dxf face F3:end(r{c1}) of " 'the face alone written' 30
Ui-ExpectNew ' alone, 1 outer and 1 inner loops, 100 x 100 mm' 'its outer circle and its hole' 30
Ui-ExpectNew "Done $name" 'the panel closed'
Expect-Ring (Join-Path $work 'ring-alone.dxf') 'the ring''s top alone'
Ui-Step 'clear the selection (Escape)'   { Ui-Key 'Escape' }

Ui-Finish 'UI Windows export face panel test'
