# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea
# The Simulate workspace's thermal studies (mitcad#3277) in the build VM, as
# tools/ui-simulate-thermal-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-thermal.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/simulate-thermal.json): a thermal study of a block
# with Temperature, Convection and Heat Generation, its check asking for the
# conductivity, Study Material, Solve (meshed and solved), Results (the
# temperatures in degrees Celsius, kept), the Browser's rows of the
# conditions, and a thermal stress study taking the thermal study's
# temperatures, ready.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-thermal-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-thermal'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate-thermal.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-thermal.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-thermal.mitcad-ui'
Ui-StartApp 'simulate-thermal' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'simulate thermal driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate thermal driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Simulation check Thermal1: body Body1: thermal conductivity not given for Plain iron' 'a thermal study asks for the conductivity'
Ui-ExpectLog 'Simulation solved Thermal1: 0 load case(s), solved' 'a thermal study meshed and solved'
Ui-ExpectLog 'Simulation check ThermalStress1: ready' 'a thermal stress study takes a thermal study''s temperatures'
Ui-ExpectLog 'TestDriver: done' 'thermal study, conditions, material, check, solve, results, rows and a thermal stress study'
Ui-StopApp
Write-Host 'PASS: Simulate thermal studies'
