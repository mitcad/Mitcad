# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionCut.cpp app/framework/CutTargetsPanel.cpp tools/cli
# A cut's preview marks red what the cut removes, and nothing in a
# component or a body left out of it (mitcad#6251): the steps of
# tools/ui-cut-preview-scope-test.sh
# (tools/ui-scripts/cut-preview-scope.mitcad-ui). Here in the Docked layout.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cut-preview-scope'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cut-preview-scope-pair.json') --save (Join-Path $work 'pair.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'cut preview scope pair fixture creation failed' }
# The holder made in the pair's folder: the link is pair.mitcad.
Push-Location $work
try {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cut-preview-scope-holder.json') --save (Join-Path $work 'holder.mitcad')
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'cut preview scope holder fixture creation failed' }
} finally {
  Pop-Location
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cut-preview-scope.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'cut-preview-scope' @('--ui=qt', '--no-mcp', '--no-recovery', '--open', (Join-Path $work 'holder.mitcad')) -Docked
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'cut preview scope driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "cut preview scope driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the red follows the checked components, for Extrude, Hole, Revolve and Combine cuts'
Ui-StopApp
Write-Host 'PASS: cut previews mark only what the cut removes'
