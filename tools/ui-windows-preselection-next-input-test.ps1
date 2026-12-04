# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/commands/InspectCommands.cpp app/commands/SheetProcessCommands.cpp tools/cli
# The shared script of tools/ui-preselection-next-input-test.sh
# (mitcad#3168) on Windows.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-preselection-next-input'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'bodies.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/preselection-next-input.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'preselection fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/preselection-next-input.mitcad-ui'
Ui-StartApp 'preselection-next-input' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'preselection driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "preselection driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the next click goes to the input after a selection made before the command'
Ui-StopApp
Write-Host 'PASS: selection before a command'
