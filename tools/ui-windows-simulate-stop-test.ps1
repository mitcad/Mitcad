# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateCancel.cpp app/simulate/MainWindowSimulate.cpp app/simulate/MainWindowSimulateMesh.cpp app/simulate/MainWindowSimulateStudies.cpp
# check-all sources: app/simulate/MainWindowSimulateAirflow.cpp app/framework/Ribbon.cpp app/framework/Command.hpp app/framework/MessageLog.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: core/flow/src core/model/src/document/simulation_airflow.rs core/model/src/document/simulation.rs core/model/src/document/simulation_job_reading.rs
# check-all sources: tools/ui-scripts/simulate-stop.mitcad-ui tools/ui-scripts/simulate-stop.json
# Stopping a solve where the user sees it (mitcad#6426) in the build VM, as
# tools/ui-simulate-stop-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-stop.mitcad-ui in the Floating and the Docked
# layout, on the bar that mitcad-cli makes (tools/ui-scripts/simulate-stop.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-stop-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-stop'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_STEP_MS = '20'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-stop.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  $design = Join-Path $work "simulate-stop-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-stop.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${chrome}: the design was not made" }
  Ui-StartApp "simulate-stop-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${chrome}: the stop driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the stop driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: a solve stopped by its button, its progress and its Browser row"
  Ui-ExpectLog 'Simulation work stopped: its window goes' "${chrome}: the app that ends stops the solve"
  if ("$(Ui-LogText)" -match 'Simulation work .* still running after ') {
    Ui-Fail "${chrome}: the solve outlived the closing: $($Matches[0])"
  }
  Ui-StopApp
}
Write-Host 'PASS: a solve stopped where the user sees it'
