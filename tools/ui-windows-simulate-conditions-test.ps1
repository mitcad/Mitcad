# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/resources/layout/default.json core/model-api/src/simulation.rs core/model/src/simulation/conditions.rs core/model/src/document/simulation_conditions.rs
# check-all sources: tools/ui-scripts/simulate-conditions.mitcad-ui tools/ui-scripts/simulate-conditions.json
# Elastic Support, Point Mass, a pressure's liquid and a load's area
# (mitcad#6151) in the build VM: the shared steps
# tools/ui-scripts/simulate-conditions.mitcad-ui (also run by
# tools/ui-simulate-conditions-test.sh on Linux and
# tools/ui-macos-simulate-conditions-test.sh) in the Floating and the Docked
# layout on the design mitcad-cli makes
# (tools/ui-scripts/simulate-conditions.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-conditions-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-conditions'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# Empty at the start: nothing of an earlier run in the same build folder.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-conditions.mitcad-ui'
foreach ($chrome in 'floating', 'docked') {
  $design = Join-Path $work "conditions-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-conditions.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  Ui-StartApp "simulate-conditions-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "$chrome`: the conditions driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$chrome`: the conditions driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "$chrome`: an elastic support, a force on a sketch's area, a point mass and a liquid set, solved and edited"
  Ui-StopApp
}
Write-Host "PASS: elastic supports, point masses, liquids and areas in both layouts"
