# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp core/model/src/simulation core/model-api/src/simulation.rs core/fea tools/cli
# Modal and buckling studies in the Simulate workspace (mitcad#3276) in the build
# VM: the shared steps tools/ui-scripts/simulate-modal.mitcad-ui (also run
# by tools/ui-simulate-modal-test.sh) on the design mitcad-cli makes
# (tools/ui-scripts/simulate-modal.json): a modal study of a free block
# solved, its modes read and its first mode animated; a buckling study
# checked, supported, loaded and solved.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-modal-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-modal'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate-modal.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-modal.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-modal.mitcad-ui'
Ui-StartApp 'simulate-modal' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail 'simulate modal driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate modal driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'modal study, settings, solve, modes, animation and a buckling study'
Ui-StopApp
Write-Host 'PASS: Simulate solves and reads modal and buckling studies'
