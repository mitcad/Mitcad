# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp
# check-all sources: app/browser/BrowserController.cpp app/framework/NoteChart.cpp app/framework/NoteRow.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea
# The Simulate workspace's nonlinear studies (mitcad#3279) in the build VM, as
# tools/ui-simulate-nonlinear-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-nonlinear.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/simulate-nonlinear.json): a nonlinear
# study of a block with Fixed and Pressure, Plasticity (from the material
# without a curve: the Browser row's warning, mitcad#3354; then bilinear),
# two load steps, Check ready, Solve (meshed and solved), Results (the last
# step with the tensile strength, the equivalent plastic strain, the steps
# animated), Convergence and Load-Displacement (drawn as a chart).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-nonlinear-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-nonlinear'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate-nonlinear.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-nonlinear.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-nonlinear.mitcad-ui'
Ui-StartApp 'simulate-nonlinear' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'simulate nonlinear driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate nonlinear driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Browser simulation: Nonlinear1 [Fixed1 fixed, Pressure1 pressure, Body1 plastic none warning] not ready' 'a plastic body without a law: its Browser row warns'
Ui-ExpectLog 'Browser simulation: Nonlinear1 [Fixed1 fixed, Pressure1 pressure, Body1 plastic bilinear material] ready' 'the plastic body bilinear from the material yield strength'
Ui-ExpectLog 'Simulation check Nonlinear1: ready' 'a nonlinear study with a plastic body is ready'
Ui-ExpectLog 'Simulation steps of Nonlinear1: 2 kept to 100 %, completed' 'a nonlinear study solved in two load steps'
Ui-ExpectLog 'Simulation step animation: Nonlinear1, 2 steps' 'the load steps animated'
# The note as shown: a no-break space before the unit (mitcad#6612).
Ui-ExpectLog ('% of the tensile strength there (360' + [char]0x00A0 + 'MPa)') 'the tensile strength against the largest stress'
Ui-ExpectLog 'Displacement chart curve: Displacement (mm) / Load (%): 3 points' 'the load-displacement curve drawn as a chart'
Ui-ExpectLog 'TestDriver: done' 'nonlinear study, plasticity, settings, check, solve, results, convergence and load-displacement'
Ui-StopApp
Write-Host 'PASS: Simulate nonlinear studies'
