# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/BrowserController.cpp core/model/src/simulation core/model-api/src/simulation.rs core/fea tools/cli
# The Simulate workspace (mitcad#1335, mitcad#3283) in the build VM: the shared
# steps tools/ui-scripts/simulate.mitcad-ui (also run by
# tools/ui-simulate-test.sh on Linux and tools/ui-macos-simulate-test.sh) on
# the design mitcad-cli makes (tools/ui-scripts/simulate.json): a study made,
# its supports, loads and material set, checked, solved, and its results and
# Browser rows read.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# Empty at the start, as the Linux test's own folder: a report an earlier
# run saved there would make Save Report ask whether to replace it.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate.mitcad-ui'
Ui-StartApp 'simulate' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail 'simulate driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "a study set up, checked and solved, its results and the Browser's rows read"
Ui-StopApp
Write-Host 'PASS: the Simulate workspace makes, checks and solves a study'
