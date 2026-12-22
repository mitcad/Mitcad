# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-viewport-locked-5826.mitcad-ui tools/ui-scripts/drafting-viewport-locked-5826.json
# A model space view's Display Locked note in its panel (mitcad#5826): the
# shared steps of tools/ui-drafting-viewport-locked-5826-test.sh.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-viewport-locked-5826-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-viewport-locked-5826'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'views.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-viewport-locked-5826.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-viewport-locked-5826.mitcad-ui'
Ui-StartApp 'drafting-viewport-locked-5826' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'viewport locked note driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "viewport locked note driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'model space view 1 panel note: Display Locked' 'the note shown while the frame has Display Locked'
Ui-ExpectLog 'TestDriver: done' "a model space view's Display Locked note"
Ui-StopApp
Write-Host "PASS: drafting: a model space view's Display Locked note"
