# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/features core/model-leaves/src/features core/model-api/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-flange-sizes.mitcad-ui tools/ui-scripts/sheet-flange-sizes.json
# Flange's sizes as dimensions in the view (mitcad#3717) in the build VM,
# as tools/ui-sheet-flange-sizes-test.sh on Linux: the shared steps
# tools/ui-scripts/sheet-flange-sizes.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sheet-flange-sizes.json): the flange
# (Inside, -90 degrees, Inner Length 15, offsets 0 and 20, a Round relief
# 12 x 25 on a 3 mm sheet with a 1 mm bend radius) edited shows its Angle,
# Length, Start Offset, End Offset, Relief Width and Relief Depth with
# their values where each is measured, and the dimensions follow the
# panel's changed Relief Depth and Length.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sheet-flange-sizes-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sheet-flange-sizes'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sheet-flange-sizes.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sheet-flange-sizes.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sheet-flange-sizes.mitcad-ui'
Ui-StartApp 'sheet-flange-sizes' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'sheet flange sizes driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sheet flange sizes driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Editing F4 with Flange' 'the flange opened in Flange'
Ui-ExpectLog 'TestDriver: done' 'the six sizes shown where measured, following the panel''s values'
Ui-StopApp
Write-Host 'PASS: Flange''s six sizes as dimensions in the view'
