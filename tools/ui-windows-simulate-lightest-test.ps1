# SPDX-License-Identifier: MIT
# check-all sources: app/simulate core/fea/src/topology core/model/src/simulation core/model-api/src/simulation_lightest.rs
# check-all sources: tools/ui-scripts/simulate-lightest.mitcad-ui tools/ui-scripts/simulate-lightest.json
# The target Lightest in the Simulate workspace (mitcad#6645) in the build
# VM, as tools/ui-simulate-lightest-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-lightest.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-lightest.json): Target Lightest in Topology
# Settings and in Optimize Infill, both solved, their numbers in Results.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-lightest-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-lightest'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-lightest.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same studies not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-lightest-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-lightest.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${chrome}: the design was not made" }
  Ui-StartApp "simulate-lightest-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(400000)) { Ui-Fail "${chrome}: the Lightest driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the Lightest driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation solved Shape: 1 load case(s), solved' "${chrome}: the lightest shape found"
  Ui-ExpectLog 'Simulation solved Print: 1 load case(s), solved' "${chrome}: the lightest print found"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: Lightest in both cards, both solved, their results"
  Ui-StopApp
}
Write-Host 'PASS: Simulate Lightest'
