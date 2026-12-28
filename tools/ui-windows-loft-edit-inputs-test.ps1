# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/commands/LoftEdit.cpp app/commands/LoftEnds.cpp app/MainWindow.cpp app/framework/CommandRegistry.cpp app/browser/TimelineHistoryList.cpp core/model/src/features/loft.rs tools/cli tools/ui-scripts/loft-edit-inputs.mitcad-ui tools/ui-scripts/loft-edit-inputs.json
# Saved lofts edited in their panels (mitcad#4625, mitcad#4669, GitHub
# mitcad/Mitcad#1608) in the build VM, as tools/ui-loft-edit-inputs-test.sh
# on Linux: the shared steps tools/ui-scripts/loft-edit-inputs.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/loft-edit-inputs.json).
# A loft of four profiles along a Centerline of three curves, a loft whose
# rails are chained differently and a surface loft along a Centerline open
# in Loft and Surface Loft from the timeline's strip and keep their inputs
# through OK; a loft with a rail of fixed geometry opens with the rail as a
# kept row (mitcad#4669), kept through OK and then removed;
# the same from the History list's rows.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-loft-edit-inputs-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-loft-edit-inputs'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# No hints in the message band, as on Linux (mitcad#7357).
Ui-Init $App $Out $QtBin @{ 'view/messageBandHints' = 'false' }
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'loft-edit-inputs.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/loft-edit-inputs.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/loft-edit-inputs.mitcad-ui'
Ui-StartApp 'loft-edit-inputs' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(330000)) { Ui-Fail 'loft edit inputs driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "loft edit inputs driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Edited F9' 'the loft along a three-curve centerline edited without a change'
Ui-ExpectLog 'Edited F11' 'the loft with rails chained differently edited without a change'
Ui-ExpectLog 'Edited F12' 'the surface loft along a centerline edited without a change'
Ui-ExpectLog 'Loft: rail 2 kept as saved' 'the fixed rail kept as a saved row'
Ui-ExpectLog 'Edited F13' 'the loft with a fixed rail edited, the rail kept and then removed'
Ui-ExpectLog 'TestDriver: done' 'the inputs kept, the fixed rail kept or removed, in the strip and the History list'
Ui-StopApp
Write-Host 'PASS: saved lofts edited in their panels, a fixed rail kept as a saved row'
