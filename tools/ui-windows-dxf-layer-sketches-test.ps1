# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/framework/TestDriver.cpp
# check-all sources: core/model-api/src/sketch_dxf_layers.rs core/dxf/src/types.rs
# Insert DXF's One sketch per layer (mitcad#5748) in the build VM, as
# tools/ui-dxf-layer-sketches-test.sh on Linux: the shared input script
# tools/ui-scripts/dxf-layer-sketches.mitcad-ui imports a layered DXF
# drawing with File > Import, One sketch per layer checked in the Insert
# DXF dialog: a sketch named Outline with the rectangle and one named Notes
# with the text, one undo step for both.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-dxf-layer-sketches-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-dxf-layer-sketches'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

# A 60 x 40 rectangle on Outline, a circle on the frozen layer Holes, a
# text on Notes; millimetres. One group code or value per line.
$plate = Join-Path $work 'plate.dxf'
$tokens = @(
  '0 SECTION 2 HEADER 9 $INSUNITS 70 4 0 ENDSEC 0 SECTION 2 TABLES 0 TABLE 2 LAYER 70 2',
  '0 LAYER 2 Outline 70 0 62 7 6 CONTINUOUS 0 LAYER 2 Holes 70 1 62 -1 6 CONTINUOUS 0 ENDTAB 0 ENDSEC',
  '0 SECTION 2 ENTITIES',
  '0 LINE 8 Outline 10 0 20 0 11 60 21 0 0 LINE 8 Outline 10 60 20 0 11 60 21 40',
  '0 LINE 8 Outline 10 60 20 40 11 0 21 40 0 LINE 8 Outline 10 0 20 40 11 0 21 0',
  '0 CIRCLE 8 Holes 10 30 20 20 40 5 0 TEXT 8 Notes 10 0 20 -5 40 2 1 PLATE',
  '0 ENDSEC 0 EOF') -join ' '
[IO.File]::WriteAllText($plate, (($tokens -split ' ') -join "`n") + "`n")
Write-Host 'ok   plate.dxf written'

# The script types the path with forward slashes, as the log shows it.
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/dxf-layer-sketches.mitcad-ui'
Ui-StartApp 'dxf-layer-sketches' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'Insert DXF driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Insert DXF driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Insert DXF offers one sketch per layer' 'One sketch per layer offered below Layers'
Ui-ExpectLog 'Inserted plate.dxf into Outline: 4 curves, 4 points, 0 texts, 1 profiles, 0 warnings' 'the rectangle in a sketch named Outline'
Ui-ExpectLog 'Inserted plate.dxf into Notes: 0 curves, 0 points, 1 texts, ' 'the text in a sketch named Notes'
Ui-ExpectLog 'Undo: Insert plate.dxf' 'one undo step for both'
Ui-ExpectLog 'TestDriver: done' 'File > Import made a sketch of each checked layer'
Ui-StopApp
Write-Host 'PASS: Insert DXF one sketch per layer'
