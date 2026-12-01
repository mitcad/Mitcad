# SPDX-License-Identifier: MIT
# check-all sources: app/view/HiddenEdgeLines.cpp app/view/AnchoredDashes.cpp app/OcctViewer.cpp app/framework/TestDriver.cpp tools/cli
# Anchored hidden-edge dashes (mitcad#2732, follow-up of mitcad#2661) in the
# build VM's compatibility profile, as tools/ui-view-hidden-dashes-test.sh on
# Linux: the shared steps tools/ui-scripts/view-hidden-dashes.mitcad-ui on
# the box and the turned component that mitcad-cli makes
# (tools/ui-scripts/view-hidden-dashes.json): a pan and an orbit lay no
# dashes again in either hidden-edge style, and a zoom does. The
# screenshots stay in the output's files folder.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-hidden-dashes-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-hidden-dashes'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'boxes.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/view-hidden-dashes.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/view-hidden-dashes.mitcad-ui'
Ui-StartApp 'view-hidden-dashes' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'hidden dashes driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "hidden dashes driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a pan and an orbit keep the hidden-edge dashes, a zoom lays them again'
Ui-StopApp
Write-Host 'PASS: anchored hidden-edge dashes (mitcad#2732)'
