# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation_kept.rs core/model-api/src/simulation_propeller.rs core/propeller
# check-all sources: tools/ui-scripts/simulate-propeller-range.mitcad-ui tools/ui-scripts/simulate-propeller.json
# The Simulate workspace's parameter ranges (mitcad#6123) in the build
# VM, as tools/ui-simulate-propeller-range-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-propeller-range.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-propeller.json): a
# propeller study solved at three pitches in Parameter Range, the best step
# by the shaft power marked, the design as it was until Use These Values
# puts that step's pitch into it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-propeller-range-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-propeller-range'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-propeller-range.mitcad-ui'
$made = Join-Path $work 'simulate-propeller-range.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-propeller.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-propeller-range-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-propeller-range-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the propeller driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the propeller driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation study type of Propeller1: propeller' "${chrome}: a propeller study made"
  Ui-ExpectLog 'Flow study Propeller1 range done: 3 step(s)' "${chrome}: three steps solved"
  Ui-ExpectLog 'Flow study Propeller1 values used: step 1: Pitch, Factor' "${chrome}: the best step's pitch put into the design"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: a range of three pitches solved on a copy, the best step marked and used"
  Ui-StopApp
}
Write-Host 'PASS: Simulate parameter ranges'
