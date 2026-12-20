# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/modify.rs core/drafting/src/transform.rs
# check-all sources: tools/ui-scripts/drafting-modify.mitcad-ui tools/ui-scripts/drafting-modify.json
# The 2D drafting modify commands (mitcad#4741) in the build VM: the steps
# tools/ui-scripts/drafting-modify.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-modify.json: Drawing1 with one A3 sheet,
# a line and a circle in its paper space): Move and Rotate of the line
# selected by a click on the sheet, a polar Array of the circle, each one
# undo step, and the sheet's picture with the ink where they now lie.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-modify-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-modify'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-modify.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-modify.mitcad-ui'
Ui-StartApp 'drafting-modify' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting modify driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting modify driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"undo":"Move in the paper space of Sheet1 of Drawing1"' 'Move ended as one undo step'
Ui-ExpectLog '"undo":"Rotate in the paper space of Sheet1 of Drawing1"' 'Rotate ended as one undo step'
Ui-ExpectLog '"undo":"Array in the paper space of Sheet1 of Drawing1"' 'the polar Array ended as one undo step'
Ui-ExpectLog 'TestDriver: done' 'the sheet shows the modified entities'
Ui-StopApp
Write-Host 'PASS: drafting modify'
