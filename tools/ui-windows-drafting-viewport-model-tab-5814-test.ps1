# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui tools/ui-scripts/drafting-viewport-model-tab-5814.json
# A model space view's drafting edited on the Model tab (mitcad#5814), and
# the Display Locked note in its panel (mitcad#5826): the shared steps of
# tools/ui-drafting-viewport-model-tab-5814-test.sh.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-viewport-model-tab-5814-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-viewport-model-tab-5814'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'views.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-viewport-model-tab-5814.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui'
Ui-StartApp 'drafting-viewport-model-tab-5814' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'viewport model tab driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "viewport model tab driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'at 150,150, scale 1:10, frame 130,140 to 170,160' 'part of the model placed at 1:10'
Ui-ExpectLog 'on the Model tab: a double-click inside, window 33.3' 'a double-click inside the entered view shows its zoomed window'
Ui-ExpectLog 'model space view 1 panel note: Display Locked' 'the note shown while the frame has Display Locked'
Ui-ExpectLog 'on the Model tab: Edit on the Model Tab, window 500,250 to 1000,500' 'Edit on the Model Tab of a view with Display Locked'
Ui-ExpectLog 'on the Model tab: a double-click inside, window 0,0 to 50,50' 'the smaller view inside another shown'
Ui-ExpectLog 'TestDriver: done' 'a model space view edited on the Model tab'
Ui-StopApp
Write-Host 'PASS: drafting: a model space view edited on the Model tab'
