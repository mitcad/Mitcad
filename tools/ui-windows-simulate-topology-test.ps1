# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea
# The Simulate workspace's topology studies (mitcad#3281) in the build VM, as
# tools/ui-simulate-topology-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-topology.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/simulate-topology.json): a topology study of a
# block with Fixed and Pressure, Topology Settings (40 % of the volume, 2 mm
# voxels, 30 iterations), Check ready, Solve (optimized, the shape checked
# as a body), Optimization History, Show Shape and Make Body.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-topology-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-topology'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate-topology.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-topology.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-topology.mitcad-ui'
Ui-StartApp 'simulate-topology' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(400000)) { Ui-Fail 'simulate topology driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate topology driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Simulation check Topology1: ready' 'a topology study is ready'
Ui-ExpectLog 'Simulation solved Topology1: 1 load case(s), solved' 'a topology study optimized and its shape checked'
Ui-ExpectLog 'Simulation topology history panel: Topology1' 'the optimization history read'
Ui-ExpectLog 'TestDriver: done' 'topology study, settings, check, solve, history, shape and body'
Ui-StopApp
Write-Host 'PASS: Simulate topology studies'
