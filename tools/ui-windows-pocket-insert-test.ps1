# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp core/model/src/features/pocket_insert.rs tools/ui-scripts/pocket-insert.json tools/ui-scripts/pocket-insert.mitcad-ui
# Pocket Insert (mitcad#3672) in the Qt frontend on Windows, with the shared
# fixture and input script.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-pocket-insert'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'pocket-insert.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/pocket-insert.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/pocket-insert.mitcad-ui'
Ui-StartApp 'pocket-insert' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'Pocket Insert driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Pocket Insert driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'three pockets cut and one edited'
Ui-StopApp
Write-Host 'PASS: Qt Pocket Insert'
