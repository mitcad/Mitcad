# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# Corner Seam and Rip (mitcad#3378) through their panels in the build VM,
# as tools/ui-sheet-corner-seam-rip-test.sh on Linux: the shared steps
# tools/ui-scripts/sheet-corner-seam-rip.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sheet-corner-seam-rip.json): a Corner
# Seam of two walls picked in the view, opened again for each seam type and
# for a wider gap that trims a wall's bend; a Face Extents rip along a
# sketch line, and a Single Point rip at a sketch point opened again for a
# point clicked on its edge.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sheet-corner-seam-rip-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sheet-corner-seam-rip'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sheet-corner-seam-rip.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sheet-corner-seam-rip.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sheet-corner-seam-rip.mitcad-ui'
Ui-StartApp 'sheet-corner-seam-rip' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(330000)) { Ui-Fail 'corner seam and rip driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "corner seam and rip driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added Corner Seam as F18' 'the corner seam was added'
Ui-ExpectLog 'Edited F18' 'the corner seam was opened again and changed'
Ui-ExpectLog 'Added Rip as F19' 'the face extents rip was added'
Ui-ExpectLog 'Added Rip as F20' 'the single point rip was added'
Ui-ExpectLog 'Edited F20' 'the single point rip took a point clicked on its edge'
Ui-ExpectLog 'TestDriver: done' 'each seam type and a gap that trims a bend, a rip along a line and at a point'
Ui-StopApp
Write-Host 'PASS: each seam type and a gap that trims a bend, a rip along a line and at a point'
