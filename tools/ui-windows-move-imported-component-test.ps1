# SPDX-License-Identifier: MIT
# Move/Copy of an .f3d imported into an open design (mitcad#2724).
# Runs the shared steps of tools/ui-move-imported-component-test.sh.
param(
  [string]$App,
  [string]$Cli,
  [string]$TestExchange,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-move-imported-component'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'host.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/move-imported-component.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
& $TestExchange --write-f3d (Join-Path $work 'imported.f3d')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the test .f3d was not written' }

$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/move-imported-component.mitcad-ui'

Ui-StartApp 'move-imported-component' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'the Move/Copy import driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the Move/Copy import driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the imported component moved from both picks with either component active'
Ui-StopApp
Write-Host 'PASS: Move/Copy of an imported component'
