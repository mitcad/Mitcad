# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasureHistory.cpp core/model-api/src/analysis.rs tools/cli
# Measure's Distance between two fixed points (mitcad#3611): the shared
# tools/ui-scripts/measure-points.mitcad-ui, as tools/ui-measure-points-test.sh
# runs it on Linux.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-measure-points'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'points.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/measure-points.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'measure points fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/measure-points.mitcad-ui'
Ui-StartApp 'measure-points' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(170000)) { Ui-Fail 'measure points driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "measure points driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'two fixed points read Distance, a point and an edge Minimum distance'
Ui-StopApp
Write-Host 'PASS: Measure between points'
