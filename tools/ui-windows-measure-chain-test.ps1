# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/CommandSession.cpp app/OcctViewer.cpp tools/cli
# Measure's reset by a click on empty space and its chain by Ctrl + click
# (mitcad#5069): the shared tools/ui-scripts/measure-chain.mitcad-ui, as
# tools/ui-measure-chain-test.sh runs it on Linux, in the Floating and the
# Docked layout.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-measure-chain'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'chain.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/measure-edge-total.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'measure chain fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/measure-chain.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Ui-StartApp "measure-chain-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(230000)) { Ui-Fail "measure chain driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "measure chain driver failed in the $layout layout (exit code $exitCode)"
  }
  Ui-ExpectLog 'Measure: a click on empty space clears Selection 1, Selection 2' "a click on empty space clears both picks ($layout)"
  Ui-ExpectLog 'TestDriver: done' "Ctrl + click chains the measurements, empty space clears them ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: Measure chain and reset'
