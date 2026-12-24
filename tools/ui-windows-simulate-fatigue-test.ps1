# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation_fatigue.rs core/model-api/src/simulation_fatigue.rs
# check-all sources: core/fea/src/fatigue tools/ui-scripts/simulate-fatigue.mitcad-ui tools/ui-scripts/simulate-fatigue.json
# check-all sources: tools/ui-scripts/simulate-fatigue-load.csv
# The Simulate workspace's fatigue studies (mitcad#6150) in the build
# VM, as tools/ui-simulate-fatigue-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-fatigue.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-fatigue.json): the Fatigue tab, New Study of a
# static study, Fatigue Settings with the S-N curve, Load Cycles with a
# history from a file, Solve, Fatigue Results with the life on the bodies,
# the study's eye, more cycles, and a static study changed.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-fatigue-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-fatigue'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-fatigue.mitcad-ui'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'ui-scripts/simulate-fatigue-load.csv') -Destination (Join-Path $work 'simulate-fatigue-load.csv') -Force
$made = Join-Path $work 'simulate-fatigue.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-fatigue.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-fatigue-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-fatigue-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the fatigue driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the fatigue driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation study type of Fatigue1: fatigue' "${chrome}: a fatigue study made"
  Ui-ExpectLog 'Fatigue verdict of Fatigue1: Cracks after about ' "${chrome}: the plate cracks before its cycles"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the settings, the load cycles, the life on the bodies, the eye and results out of date"
  Ui-StopApp
}
Write-Host 'PASS: Simulate fatigue studies'
