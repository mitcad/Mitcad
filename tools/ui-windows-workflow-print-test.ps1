# SPDX-License-Identifier: MIT
# Input-driven Windows UI test for the build VM, the workflow's last part
# (tools/ui-windows-workflow-test.ps1 has the first): 3D Print's panel and
# what it remembers.
#  15. 3D Print's panel (mitcad#234) on a design mitcad-cli makes, a plate,
#      a cube and a surface body: with nothing selected the plate and the
#      cube are in Bodies and highlighted, the surface left out; a click on
#      the cube takes it and its highlight out, a click on the surface picks
#      nothing; Send writes the plate's file alone.
#  16. Open in: Folder only (mitcad#1726): sent, the files' folder instead
#      of the slicer; the next panel opens on Folder only, the settings'
#      slicer still listed, and a send to it is remembered again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-workflow-print-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-workflow-print'),
  [string]$QtBin = '')

# The format the last send of part 10 leaves in the settings
# (ui-windows-workflow-versions-test.ps1).
$printFormat = '3mf'
. (Join-Path $PSScriptRoot 'ui-windows-workflow-lib.ps1')

Own-Projects
$cli = Find-Cli
Write-Host "--- 3D Print's panel: the bodies picked in the view (mitcad#234)"
# A 20 x 10 x 5 plate (F1), a 10 mm cube (F2) and a surface body: an open
# tube of 10 mm diameter, 20 high, lofted between two circles (F3, F5 on
# Plane1 F4; Loft1 F6).
$printScript = Join-Path $work 'print.json'
$printDesign = Join-Path $work 'print.mitcad'
Set-Content -Encoding ascii $printScript @'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 20, "width": 10, "height": 5, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [30, 0],
    "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [55, 5], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 20}}},
  {"cmd": "sketch.create", "plane": "F4"},
  {"cmd": "sketch.add_circle", "sketch": "F5", "center": [55, 5], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "loft", "sections": [
    {"type": "profile", "sketch": "F3", "region": "r{c1}"}, {"type": "profile", "sketch": "F5", "region": "r{c1}"}],
    "surface": true, "operation": "new_body"}},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Plate"},
  {"cmd": "rename_body", "uid": "F2.b0", "name": "Cube"},
  {"cmd": "rename_body", "uid": "F6.b0", "name": "Surface"}
]
'@
$made = & $cli run $printScript --save $printDesign
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $printDesign)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }
Ui-StartApp 'print' @('--open', $printDesign)
Ui-ExpectLog "Opened $workLogged/print.mitcad" 'the design opened'
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-ExpectLog 'Body F6.b0 at ' 'the bodies placed in the view'
Remove-Item -Force $slicerArgs -ErrorAction SilentlyContinue
Ui-Mark
Ui-Step '3D print (Shift+F9)'            { Ui-Key 'shift+F9' }
Ui-ExpectNew '3D Print: left out Surface (a surface body)' 'the surface body left out'
Ui-ExpectNew '3D Print panel: 2 visible: Plate, Cube; format 3mf' 'the panel: the plate and the cube, 3MF remembered'
Ui-ExpectNew 'Send to Slicer Bodies: 2 bodies [body F1.b0; body F2.b0]' 'both solids in Bodies'
Ui-ExpectNew 'View body highlights: F1.b0, F2.b0' 'both highlighted'
Ui-Mark
Ui-Step 'click the cube'                 { Ui-ClickLogged 'Body F2.b0' }
Ui-ExpectNew 'Send to Slicer Bodies: 1 body [body F1.b0]' 'the click took the cube out'
Ui-ExpectNew 'View body highlights: F1.b0' 'and its highlight'
Ui-Mark
Ui-Step 'click the surface'              { Ui-ClickLogged 'Body F6.b0' }
Start-Sleep -Milliseconds 500
$since = @(Ui-LogLines)
$since = $since[$script:UiMark..($since.Count - 1)]
if ($since | Where-Object { $_.Contains('Send to Slicer Bodies:') -or $_.Contains('View body highlights:') }) {
  Ui-Fail "the click on the surface body changed Bodies: $($since -join ' / ')"
}
Write-Host 'ok   the surface body cannot be picked'
Ui-Mark
Ui-Step 'send (Enter)'                   { Ui-Key 'Return' }
Ui-ExpectNew '3D Print: 1 bodies as 3mf (high) to ' 'the plate written'
$sentLine = Ui-LastMatch '3D Print: 1 bodies as 3mf \(high\) to .*: (.*)$'
if ($sentLine -notmatch '^Plate \d+ triangles' -or $sentLine.Contains('Cube')) { Ui-Fail "3D Print wrote: $sentLine" }
$got = @(Slicer-Arguments)
$printFile = [IO.Path]::GetFullPath((Join-Path $printTemp 'mitcad-print\print\print.3mf'))
if ($got.Count -ne 1 -or $got[0] -ne $printFile) { Ui-Fail "the slicer's arguments: $($got -join ' | ')" }
Write-Host "ok   the plate alone sent: $sentLine"

Write-Host '--- Open in: Folder only is remembered (mitcad#1726)'
$settingsFile = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
Remove-Item -Force $slicerArgs -ErrorAction SilentlyContinue
Ui-Mark
Ui-Step '3D print (Shift+F9)'            { Ui-Key 'shift+F9' }
Ui-ExpectNew 'Panel Send to Slicer input slicer at ' 'the panel laid out'
# Folder only is the entry above the settings' slicer.
Ui-Step 'Open in: Folder only (wheel)'   { Ui-WheelLogged 'Panel Send to Slicer input slicer' 1 }
Ui-ExpectNew 'Send to Slicer: Open in = Folder only' 'Folder only chosen'
Ui-Step 'send (Enter)'                   { Ui-Key 'Return' }
# The folder is logged, not opened (MITCAD_TEST_LOG_URLS).
Ui-ExpectNew '3D Print: opened ' "the files' folder instead of the slicer"
Ui-ExpectNew 'Done Send to Slicer' 'sent'
# The application logs a start, or that it failed, before it is done: the
# stand-in slicer's own file would come seconds later.
$startedSlicer = @(Ui-NewLines | Where-Object { $_ -match '^3D Print: (started .*|.* did not start)' })
if ($startedSlicer.Count -gt 0) { Ui-Fail "the slicer was started with Folder only: $($startedSlicer[0])" }
if (-not (Select-String -Quiet -Pattern '^folderOnly=true$' -Path $settingsFile)) { Ui-Fail 'Folder only is not in the settings' }
Write-Host 'ok   no slicer started, Folder only in the settings'
Ui-Mark
Ui-Step '3D print again (Shift+F9)'      { Ui-Key 'shift+F9' }
Ui-ExpectNew 'Panel Send to Slicer input slicer at ' 'the panel laid out'
Ui-ExpectNew '3D Print panel: ' "the panel's line"
$panelLine = @(Ui-NewLines | Where-Object { $_.Contains('3D Print panel: ') })[-1]
if (-not $panelLine.Contains(', slicer none; slicers Folder only | Fake slicer - ')) {
  Ui-Fail "the next panel does not open on Folder only with the settings' slicer listed: $panelLine"
}
Write-Host "ok   the next panel opens on Folder only, the settings' slicer still listed"
# The slicer again: remembered the same way.
Ui-Step 'Open in: the slicer (wheel)'    { Ui-WheelLogged 'Panel Send to Slicer input slicer' -1 }
Ui-ExpectNew 'Send to Slicer: Open in = Fake slicer - ' 'the slicer chosen'
Ui-Step 'send (Enter)'                   { Ui-Key 'Return' }
Ui-ExpectNew '3D Print: started ' 'the slicer started'
$got = @(Slicer-Arguments)
if ($got.Count -ne 1 -or $got[0] -ne $printFile) { Ui-Fail "the slicer's arguments: $($got -join ' | ')" }
if (-not (Select-String -Quiet -Pattern '^folderOnly=false$' -Path $settingsFile)) { Ui-Fail 'Folder only is still in the settings' }
Write-Host 'ok   the slicer remembered again'

Ui-Finish 'UI Windows workflow test (print)'
