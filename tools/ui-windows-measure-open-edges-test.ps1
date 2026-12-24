# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/OpeningEdges.cpp app/OcctViewer.cpp tools/cli
# Measure picks and measures single open edges of surface bodies
# (mitcad#6374): the shared tools/ui-scripts/measure-open-edges.mitcad-ui,
# as tools/ui-measure-open-edges-test.sh runs it on Linux.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-measure-open-edges'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'open-edges.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/measure-open-edges.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'measure open edges fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/measure-open-edges.mitcad-ui'
Ui-StartApp 'measure-open-edges' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(230000)) { Ui-Fail 'measure open edges driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "measure open edges driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'open edges picked and measured alone, in a pair, added up and on the selection card'
Ui-StopApp
Write-Host 'PASS: Measure on open edges of surface bodies'
