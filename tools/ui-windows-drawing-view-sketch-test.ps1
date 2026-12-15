# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_view_sketch.rs
# check-all sources: tools/ui-scripts/drawing-view-sketch.mitcad-ui tools/ui-scripts/drawing-view-sketch.json
# Line and Arc that follow what they snap to, and Hatch (mitcad#3323) in
# the build VM, as tools/ui-drawing-view-sketch-test.sh on Linux: the
# shared steps tools/ui-scripts/drawing-view-sketch.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drawing-view-sketch.json): a Line
# between two of a plate's corners in its top view follows the corner when
# the plate gets longer, Hatch at 135 degrees hatches the plate's outline,
# a Circle and a Line from a quadrant follow a hole when the pitch changes,
# a Rectangle is four lines in one undo step (mitcad#4685), and Export PDF
# writes the sheet.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-view-sketch-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-view-sketch'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
# An earlier run's PDF goes: the file dialog's completer would offer it
# and take the Return that should export.
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $work 'sheet.pdf')
$design = Join-Path $work 'plate.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-view-sketch.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-view-sketch.mitcad-ui'
Ui-StartApp 'drawing-view-sketch' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'Line and Hatch driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Line and Hatch driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing line 1 from 130.00,135.00 to 190.00,165.00' 'the line followed its corner'
Ui-ExpectLog 'Drawing hatch 2: ' 'the hatch was drawn'
Ui-ExpectLog 'Drawing circle 3 about 150.00,150.00, radius 15.00' 'the pitch circle followed the holes'
Ui-ExpectLog 'Drawing line 4 from 165.00,148.00' 'the line followed the quadrant'
Ui-ExpectLog 'Drawing line 8 from ' 'the rectangle was drawn'
if (-not (Test-Path (Join-Path $work 'sheet.pdf'))) { Ui-Fail 'the PDF was not written' }
Ui-ExpectLog 'TestDriver: done' 'Line followed its snaps, Hatch hatched, the PDF was written'
Ui-StopApp
Write-Host 'PASS: drawing Line and Arc references and Hatch'
