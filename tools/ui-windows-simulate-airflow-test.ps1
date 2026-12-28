# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/AirflowOverlay.cpp app/view/FlowSceneOverlay.cpp app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation/airflow.rs core/model/src/document/simulation_airflow.rs core/flow
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_airflow.rs
# check-all sources: tools/ui-scripts/simulate-airflow.mitcad-ui tools/ui-scripts/simulate-airflow-docked.mitcad-ui
# check-all sources: tools/ui-scripts/simulate-airflow.json
# The Simulate workspace's airflow studies (mitcad#6076) in the build VM, as
# tools/ui-simulate-airflow-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-airflow.mitcad-ui in the Floating layout, and what
# the Docked layout places of them, tools/ui-scripts/simulate-airflow-docked.mitcad-ui,
# in that one, on the round bar that mitcad-cli makes
# (tools/ui-scripts/simulate-airflow.json): the External Flow tab, New Study, Incoming Flow
# with its estimate and warning, Check, Solve on the processor, the results'
# picture and its choices, a probe, and the flow shown while it is solved.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-airflow-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-airflow'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_STEP_MS = '100'
$scripts = @{ floating = 'simulate-airflow.mitcad-ui'; docked = 'simulate-airflow-docked.mitcad-ui' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_INPUT = Join-Path (Join-Path $PSScriptRoot 'ui-scripts') $scripts[$chrome]
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-airflow-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-airflow.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${chrome}: the design was not made" }
  Ui-StartApp "simulate-airflow-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${chrome}: the airflow driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the airflow driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation study type of ExternalFlow1: airflow' "${chrome}: an airflow study made"
  Ui-ExpectLog 'Simulation check ExternalFlow1: ready' "${chrome}: the airflow study is ready"
  Ui-ExpectLog 'Simulation airflow of ExternalFlow1: settled, drag 0.000' "${chrome}: the drag settled"
  if ($chrome -eq 'floating') {
    Ui-ExpectLog 'Simulation airflow so far of ExternalFlow1: travel ' "${chrome}: the flow shown while it is solved"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the wind, the solve, the results' picture and its choices, and a probe"
  Ui-StopApp
}
Write-Host 'PASS: Simulate airflow studies'
