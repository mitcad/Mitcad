# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/MoveCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/sheet-walls.mitcad-ui tools/ui-scripts/sheet-walls.json tools/cli
# Sheet Walls of an Extrude cut and Targets and Sheet Walls of a Combine Cut
# (mitcad#3376, after mitcad#3088 and mitcad#3176) in the build VM, as
# tools/ui-sheet-walls-test.sh on Linux: the shared steps
# tools/ui-scripts/sheet-walls.mitcad-ui on the design that mitcad-cli makes
# (tools/ui-scripts/sheet-walls.json): the rows, their options and choices,
# an Extrude cut set to Square to Sheet and to Cutter's Walls, a Combine Cut
# across the components with Square to Sheet and Cutter's Walls, the sheets
# and Flat Patterns that follow, and each feature opened again with its
# stored choices.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sheet-walls-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sheet-walls'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sheet-walls.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sheet-walls.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sheet-walls.mitcad-ui'

Ui-StartApp 'sheet-walls' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Extrude: Sheet Walls = Square to Sheet' 'the Extrude cut set to Square to Sheet'
Ui-ExpectLog "Extrude: Sheet Walls = Cutter's Walls" "the Extrude cut set to Cutter's Walls"
Ui-ExpectLog 'Combine: Targets = Components' 'the Combine Cut across the components'
Ui-ExpectLog 'Added Combine as F12' 'the Combine Cut added'
Ui-ExpectLog 'Edited F12' 'the Combine Cut edited'
Ui-ExpectLog 'TestDriver: done' 'the rows, their results and the stored choices'
Ui-StopApp
Write-Host 'PASS: sheet walls of Extrude and Combine cuts'
