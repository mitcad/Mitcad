# SPDX-License-Identifier: MIT
# Input-driven Windows UI test for the build VM: the basic workflows through
# the real UI, with mouse and keyboard messages posted to the window
# (tools/ui-windows-lib.ps1 says why not SendInput or UI Automation):
#   1. Create Sketch on XY (a click on the plane), a 40 x 25 mm rectangle
#      (a click at the origin, the sizes typed), Finish Sketch (Ctrl+Enter).
#   2. Extrude (E) 20 mm: a 20000 mm3 body.
#   3. Fillet (F) the edges of the top face (a click on it), 2 mm.
#   4. Autosave, every 2 s for the test (MITCAD_TEST_AUTOSAVE_SECONDS): the
#      changed design is in the test's recovery folder (QSaveFile and
#      QLockFile on Windows).
#   5. Recovery: the app killed and started again offers the design; Restore
#      brings it back, and the new session takes over its files.
#   6. Save As (Ctrl+Shift+S) through Qt's file dialog, which removes the
#      autosaved files; New (Ctrl+N); Open (Ctrl+O) the file again: the
#      body recomputed with the saved volume (Physical Properties, which
#      also shows its Bounding Box and face, edge and vertex counts,
#      mitcad#1095), so the recovered design was the filleted one.
#   7. Export a STEP file through the Export dialog, and a web page (mitcad#423:
#      one .html file with the design's data, its size in the log); New;
#      Import the STEP file: a base feature of the same volume; undo (Ctrl+Z).
# The numbers go on in the tests that were one with this:
# ui-windows-workflow-versions-test.ps1 (8 to 11),
# ui-windows-workflow-features-test.ps1 (12 to 14) and
# ui-windows-workflow-print-test.ps1 (15 and 16).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-workflow-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-workflow'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-workflow-lib.ps1')

Write-Host '--- Sketch, extrude, fillet'
Ui-StartApp 'workflow'
Ui-Step 'create sketch on XY (F7)'       { Ui-CreateSketch 'F7' 'xy' }
Ui-Step 'rectangle tool (R)'             { Ui-Key 'r' }
Ui-Step 'first corner at the origin'     { Ui-SketchClick 0 0 }
Ui-Step 'width 40 (Tab) height 25'       { Ui-Type '40'; Ui-Key 'Tab'; Ui-Type '25' }
Ui-Step 'confirm (Enter)'                { Ui-Key 'Return' }
Ui-ExpectLog 'Added rectangle 40 x 25 mm at (0, 0)' 'rectangle 40 x 25 at the origin'
Ui-Step 'finish sketch (Ctrl+Enter)'     { Ui-Key 'ctrl+Return' }
Ui-ExpectLog 'Sketch finished' 'sketch finished'

Ui-Mark
Ui-Step 'extrude (E)'                    { Ui-Key 'e' }
Ui-ExpectNew 'Command Extrude started' 'Extrude started with the new profile'
Ui-Step 'type the distance 20'           { Ui-TypeIn 'Panel Extrude input distance' '20' }
Ui-Step 'confirm (Enter)'                { Ui-Key 'Return' }
Ui-ExpectNew 'Added extrude (New Body), distance 20' 'extrusion built'
Ui-ExpectVolume 'New body \S+ \(F2\.b0\): volume ([0-9.]+) mm3' 20000 'the extruded body'

Ui-Mark
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-Step 'fillet (F)'                     { Ui-Key 'f' }
Ui-ExpectNew 'Pick places:' 'Fillet logs where its picks are'
Ui-Step 'pick the top face'              { Ui-ClickPick 'face F2.b0/F2:end(' }
Ui-ExpectNew 'Fillet Edges: 1 face' 'the top face picked'
Ui-Step 'confirm (Enter)'                { Ui-Key 'Return' }
Ui-ExpectNew 'Added fillet on 4 edge(s)' "fillet on the face's 4 edges"
Ui-ExpectNew 'Body Body1 (F2.b0): volume 20000.000 -> ' 'the fillet took material off'
# Four edges of 2 * 40 + 2 * 25 mm lose (1 - pi/4) r^2 each per length;
# where two meet, the removed corners overlap by r^3 (5/3 - pi/2).
$r = 2.0
$expected = 20000 - (1 - [Math]::PI / 4) * $r * $r * 130 + 4 * [Math]::Pow($r, 3) * (5.0 / 3 - [Math]::PI / 2)
Ui-ExpectVolume 'Body Body1 \(F2\.b0\): volume 20000\.000 -> ([0-9.]+) mm3' $expected 'the filleted body'
$filleted = [double]::Parse((Ui-LastMatch 'Body Body1 \(F2\.b0\): volume 20000\.000 -> ([0-9.]+) mm3'), $invariant)

Write-Host '--- Autosave'
Ui-ExpectLog 'Autosaved Untitled: ' 'the changed design was autosaved'
# Within one interval more the last change is written, and nothing after
# it: the autosave with the fillet looked for until then (mitcad#870: one
# look after a fixed 2.5 s before); the checks below say what is wrong if
# it did not come.
$clock = [Diagnostics.Stopwatch]::StartNew()
do {
  try {
    $metadata = @(Get-ChildItem $script:UiAutosave -Filter '*.json')
    if ($metadata.Count -eq 1) {
      $about = Get-Content -Raw $metadata[0].FullName | ConvertFrom-Json
      $autosaved = Join-Path $script:UiAutosave $about.project
      if ((Test-Path $autosaved) -and (Get-Item $autosaved).Length -eq $about.size) {
        $features = (Get-Content -Raw $autosaved | ConvertFrom-Json).features | ForEach-Object { $_.type }
        if (($features -join ',') -eq 'sketch,extrude,fillet') { break }
      }
    }
  } catch {
    # A file being written: looked at again.
  }
  Start-Sleep -Milliseconds 100
} while ($clock.ElapsedMilliseconds -lt 2500)
$metadata = @(Get-ChildItem $script:UiAutosave -Filter '*.json')
if ($metadata.Count -ne 1) { Ui-Fail "$($metadata.Count) autosave sessions in $($script:UiAutosave)" }
$about = Get-Content -Raw $metadata[0].FullName | ConvertFrom-Json
if ($about.format -ne 'mitcad-autosave' -or $about.version -ne 2 -or $about.document -ne 'Untitled') {
  Ui-Fail "autosave metadata: $($about | ConvertTo-Json -Compress)"
}
$autosaved = Join-Path $script:UiAutosave $about.project
if (-not (Test-Path $autosaved) -or (Get-Item $autosaved).Length -ne $about.size) {
  Ui-Fail "the autosaved project file is not the size its metadata gives ($($about.size))"
}
$features = (Get-Content -Raw $autosaved | ConvertFrom-Json).features | ForEach-Object { $_.type }
if (($features -join ',') -ne 'sketch,extrude,fillet') { Ui-Fail "autosaved features: $($features -join ',')" }
if (-not (Test-Path (Join-Path $script:UiAutosave "$($about.session).lock"))) { Ui-Fail 'no lock of the session' }
Write-Host 'ok   the project file with the fillet, its metadata and the lock'

Write-Host '--- Recovery after a crash'
# Killed, the app leaves its session; started again, it finds the lock stale
# (the process is gone) and offers the design.
Ui-StopApp
Ui-StartApp 'recovered' -Recovery
Ui-ExpectLog 'Recovery: 1 document(s) found' 'the killed session is offered'
Ui-ExpectLog 'Recoverable Untitled: never saved, autosaved ' 'the untitled design'
Ui-FocusDialog '^Recover Unsaved Work$'
Ui-Mark
Ui-Step 'restore (Enter)'                { Ui-Key 'Return' }
Ui-FocusMain
Ui-ExpectNew 'Recovered Untitled from autosave of ' 'restored'
Ui-ExpectNew 'Bodies shown: F2.b0' 'the filleted body recomputed and shown'
Ui-ExpectNew "Recovered session $($about.session) removed" "this session wrote it and removed the killed one's files"
$metadata = @(Get-ChildItem $script:UiAutosave -Filter '*.json')
if ($metadata.Count -ne 1) { Ui-Fail "$($metadata.Count) autosave sessions in $($script:UiAutosave)" }
$session = (Get-Content -Raw $metadata[0].FullName | ConvertFrom-Json).session
if ($session -eq $about.session) { Ui-Fail 'the killed session is still there' }
Write-Host "ok   the design is in this session's files"

Write-Host '--- Save, new, open'
$project = Join-Path $work 'block.mitcad'
Ui-Mark
Ui-Step 'save as (Ctrl+Shift+S)'         { Ui-Key 'ctrl+shift+s' }
Ui-Step 'type the path'                  { Type-Into-Dialog '^Save As$' $project }
Ui-ExpectNew "Saved $workLogged/block.mitcad" 'saved through the dialog'
if (-not (Test-Path $project)) { Ui-Fail 'no project file' }
Ui-ExpectNew 'Autosave removed for Untitled' 'saving removed the autosaved files'
$left = @(Get-ChildItem $script:UiAutosave | ForEach-Object { $_.Name })
if ($left.Count -ne 1 -or $left[0] -ne "$session.lock") { Ui-Fail "left in the recovery folder: $($left -join ', ')" }
Write-Host 'ok   only the lock of the session is left'
# New opens a second document beside the saved one (mitcad#1172); opening
# the saved path then activates its window instead of reading it again, as
# workflow-recovery.mitcad-ui checks on Linux and macOS.
$saved = Ui-LastMatch 'Document window active: (window-[0-9]+)'
if (-not $saved) { Ui-Fail 'no active document window logged' }
Ui-Step 'new (Ctrl+N)'                   { Ui-Key 'ctrl+n' }
Ui-ExpectNew 'New document' 'an empty document'
Ui-ExpectNew 'Document window created: ' 'in a document window of its own'
$open = Ui-LastMatch 'Document window created: window-[0-9]+ \(([0-9]+) open\)'
if ($open -ne '2') { Ui-Fail "documents open after New: '$open', expected 2" }
Write-Host 'ok   the saved design stays open beside it'
Ui-Mark
Ui-Step 'open (Ctrl+O)'                  { Ui-Key 'ctrl+o' }
Ui-Step 'type the path'                  { Type-Into-Dialog '^Open$' $project }
Ui-ExpectNew "Document window active: $saved" 'the saved design''s window activated through the dialog'
if (Ui-NewLines | Where-Object { $_.Contains("Opened $workLogged/block.mitcad") }) {
  Ui-Fail 'the open design was read again'
}
Write-Host 'ok   the open design was not read again'
Ui-Mark
Ui-Step 'physical properties (F8)'       { Ui-Key 'F8' }
Ui-ExpectNew 'Physical properties: Body1 in Component1:1 volume' 'the properties dialog opened'
$reopened = [double]::Parse((Ui-LastMatch 'Physical properties: Body1 in Component1:1 volume ([0-9.]+)'), $invariant)
if ([Math]::Abs($reopened - $filleted) -gt 1e-3) { Ui-Fail "reopened volume $reopened, saved $filleted" }
Write-Host "ok   the reopened body has the saved volume: $reopened mm3"
# The window's Bounding Box along the design's axes and the counts
# (mitcad#1095): the fillet keeps the block's 40 x 25 x 20 mm.
Ui-ExpectNew 'Physical properties window "Properties": Body1 in Component1:1: Bounding Box 40 x 25 x 20 mm, Faces / Edges / Vertices ' 'the window shows the bounding box'
$counts = Ui-LastMatch 'Physical properties window "Properties": Body1 in Component1:1: [^;]*Faces / Edges / Vertices ([0-9]+ / [0-9]+ / [0-9]+);'
if (-not $counts -or ($counts -split ' / ' | Where-Object { [int]$_ -le 0 })) { Ui-Fail "the window's face, edge and vertex counts: '$counts'" }
Write-Host "ok   the window shows the faces, edges and vertices: $counts"
Ui-Step 'close the dialog (Esc)'         { Ui-FocusDialog '^Properties$'; Ui-Key 'Escape'; Ui-FocusMain }

Write-Host '--- Export and import STEP'
$step = Join-Path $work 'block.step'
Ui-Mark
Ui-Step 'export (Shift+F12)'                    { Ui-Key 'Shift+F12' }
Ui-Step 'type the path'                  { Type-Into-Dialog '^Export$' $step }
Ui-ExpectNew "Exported ${step}: step, 1 body" 'the body written as STEP'
if (-not (Test-Path $step)) { Ui-Fail 'no STEP file' }
Write-Host '--- Export a web page (mitcad#423)'
$html = Join-Path $work 'block.html'
Ui-Mark
Ui-Step 'export (Shift+F12)'                    { Ui-Key 'Shift+F12' }
Ui-Step 'type the path'                  { Type-Into-Dialog '^Export$' $html }
Ui-ExpectNew "Exported ${html}: html, 1 body(ies), " 'the body written as a web page'
if (-not (Test-Path $html)) { Ui-Fail 'no web page' }
$size = (Get-Item $html).Length
Ui-ExpectNew "Exported ${html}: html, 1 body(ies), $size bytes" 'the log says the page''s size'
if (-not (Select-String -Path $html -SimpleMatch 'id="mitcad-data"' -Quiet)) { Ui-Fail 'no design data in the page' }
if (Select-String -Path $html -SimpleMatch '<!--MITCAD:' -Quiet) { Ui-Fail 'a placeholder left in the page' }
Write-Host 'ok   the page holds the design''s data'
Ui-Step 'new (Ctrl+N)'                   { Ui-Key 'ctrl+n' }
Ui-ExpectNew 'New document' 'an empty document'
Ui-Mark
Ui-Step 'import (F11)'                   { Ui-Key 'F11' }
Ui-Step 'type the path'                  { Type-Into-Dialog '^Import$' $step }
# The new design is empty (only its Component1): Import asks nothing about
# where the file goes and the file goes into Component1 (mitcad#1629,
# mitcad#1826), as workflow-recovery.mitcad-ui checks on Linux and macOS.
Ui-ExpectNew 'Imported block.step as' 'the STEP came in as a base feature'
if (Ui-NewLines | Where-Object { $_.Contains('Import place dialog opened') }) {
  Ui-Fail 'Import asked where the file goes in the new, empty design'
}
Write-Host 'ok   nothing asked about where the file goes'
$imported = Ui-LastMatch 'New body \S+ \(F\d+\.b0\): volume ([0-9.]+) mm3'
if ($null -eq $imported) { Ui-Fail 'no volume of the imported body' }
$imported = [double]::Parse($imported, $invariant)
if ([Math]::Abs($imported - $filleted) -gt 1e-6 * $filleted) { Ui-Fail "imported volume $imported, exported $filleted" }
Write-Host "ok   the imported body has the exported volume: $imported mm3"
Ui-Step 'undo the import (Ctrl+Z)'       { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Undo: Import block.step' 'the import is one undo step'

Ui-Finish 'UI Windows workflow test'
