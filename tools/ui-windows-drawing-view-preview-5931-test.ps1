# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/framework/TestDriverSketch.cpp core/model-api/src/drawings.rs
# check-all sources: core/model-api/src/drawing_view_preview.rs
# check-all sources: tools/ui-scripts/drawing-view-preview-5931.mitcad-ui tools/ui-scripts/drawing-view-preview-5931.json
# Previews of views being placed (mitcad#5931): the shared input script
# tools/ui-scripts/drawing-view-preview-5931.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-view-preview-5931.json: a block
# and its front view at 1:1): Base View at 1:2 shown where the click puts it
# at its scale and placed there from the projection cache in one undo step,
# the projected view beside it worked out in a job and kept in line, a
# detail at 5:1 shown where it goes and Esc placing nothing.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-view-preview-5931-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-view-preview-5931'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'block.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-view-preview-5931.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-view-preview-5931.mitcad-ui'
Ui-StartApp 'drawing-view-preview-5931' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'view preview driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "view preview driver failed (exit code $exitCode)"
}
# Its place follows the pointer, which lands on a pixel: the input script
# checks it to the millimetre; here its size and scale.
Ui-ExpectLog ', 20.0 x 10.0 mm, scale 0.5, ' 'Base View at 1:2 shown at the pointer at its size'
Ui-ExpectLog ' mm, scale 5, ' 'the detail at 5:1 shown where it goes'
Ui-ExpectLog 'TestDriver: done' 'the views shown where they go at their scale, placed from the cache, Esc places nothing'
Ui-StopApp
Write-Host 'PASS: drawing: previews of views being placed'
