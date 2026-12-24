# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation_pump.rs core/pump
# check-all sources: tools/ui-scripts/simulate-pump.mitcad-ui tools/ui-scripts/simulate-pump.json
# The Simulate workspace's pump studies (mitcad#6075) in the build
# VM, as tools/ui-simulate-pump-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-pump.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-pump.json): the Pump
# tab, New Study, Pump Operating Point with the impeller as read, Solve,
# Pump Results with the casing in words and the two arrows at a blade, the
# throat area given, and the study's eye.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-pump-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-pump'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-pump.mitcad-ui'
$made = Join-Path $work 'simulate-pump.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-pump.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-pump-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-pump-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the pump driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the pump driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation study type of Pump1: pump' "${chrome}: a pump study made"
  Ui-ExpectLog 'Simulation scene: Pump1 2 arrows ' "${chrome}: the two arrows at a blade shown"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the operating point, results with the arrows at a blade, a given throat area and the eye"
  Ui-StopApp
}
Write-Host 'PASS: Simulate pump studies'
