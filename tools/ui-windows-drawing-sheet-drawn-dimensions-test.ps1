# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui tools/ui-scripts/drawing-sheet-drawn-dimensions.json
# Snaps and picks on geometry drawn on the sheet (mitcad#5553) in the build
# VM, as tools/ui-drawing-sheet-drawn-dimensions-test.sh on Linux: the
# shared steps tools/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui on
# the design that mitcad-cli makes
# (tools/ui-scripts/drawing-sheet-drawn-dimensions.json, an empty drawing):
# a rectangle and a circle drawn on the sheet, a line snapped to them, a
# side dimensioned by its middle, another by its corners, the circle's
# diameter by its rim; the corner dragged, the dimensions follow; Undo.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-sheet-drawn-dimensions-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-sheet-drawn-dimensions'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sheet.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-sheet-drawn-dimensions.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui'
Ui-StartApp 'drawing-sheet-drawn-dimensions' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(270000)) { Ui-Fail 'sheet drawn dimensions driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sheet drawn dimensions driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing pick on the sheet: circle' 'the circle picked by its rim'
Ui-ExpectLog 'Drawing rectangle 1 corner 2 dragged to 100.0,90.0' 'the corner dragged'
Ui-ExpectLog ': number 1 at ' 'a balloon on the corner (mitcad#5682)'
Ui-ExpectLog 'Drawing place snapped to end on the sheet at 40.00,40.00' 'the text on the corner'
Ui-ExpectLog 'TestDriver: done' 'the drawn geometry dimensioned and followed'
Ui-StopApp
Write-Host 'PASS: drawing sheet drawn dimensions'
