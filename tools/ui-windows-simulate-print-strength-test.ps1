# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model/src/document/simulation_printed.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_printed.rs core/fea
# check-all sources: tools/ui-scripts/simulate-print-strength.mitcad-ui tools/ui-scripts/simulate-print-strength.json
# The Simulate workspace's print strength studies (mitcad#5986) in the build
# VM, as tools/ui-simulate-print-strength-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-print-strength.mitcad-ui in the Floating and the
# Docked layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-print-strength.json): the Print Strength tab
# (in the Floating layout it fits 1024 px with its labels), New Study, Study
# Material, Fixed and Pressure, Print Settings with each value's source and
# a layer height of the study's own, Use in Print Settings, Check ready,
# Solve and the printed safety factors in Results.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-print-strength-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-print-strength'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-print-strength.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-print-strength-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-print-strength.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${chrome}: the design was not made" }
  Ui-StartApp "simulate-print-strength-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(400000)) { Ui-Fail "${chrome}: the print strength driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the print strength driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation study type of PrintStrength1: print_strength' "${chrome}: a print strength study made"
  Ui-ExpectLog 'Simulation print settings used: PrintStrength1: layer_height into F1.b0' "${chrome}: Use in Print Settings wrote the study's own value"
  Ui-ExpectLog 'Simulation check PrintStrength1: ready' "${chrome}: the print strength study is ready"
  Ui-ExpectLog 'Simulation solved PrintStrength1: 1 load case(s), solved' "${chrome}: the print strength study solved"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: print settings and their sources, check, solve and the printed safety factors"
  if ($chrome -eq 'floating') {
    $collapsed = Get-Content -LiteralPath $script:UiLog | Where-Object { $_ -match '^Ribbon collapsed SIMULATE_PRINT_STRENGTH: ' } | Select-Object -Last 1
    if ($collapsed -ne 'Ribbon collapsed SIMULATE_PRINT_STRENGTH: none') {
      Ui-Fail "${chrome}: the Print Strength tab does not fit 1024 px with its labels ('$collapsed')"
    }
    Write-Host "ok   ${chrome}: the Print Strength tab fits 1024 px with its labels"
  }
  Ui-StopApp
}
Write-Host 'PASS: Simulate print strength studies'
