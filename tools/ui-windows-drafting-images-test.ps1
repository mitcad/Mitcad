# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_images.rs core/drafting/src/underlay.rs core/drafting/src/underlay core/drafting/src/render/underlay.rs core/drafting/src/command/image_cmds.rs core/model-drawing/src/plot_image.rs
# check-all sources: tools/ui-scripts/drafting-images.mitcad-ui tools/ui-scripts/drafting-images.json tools/ui-scripts/drafting-images-plan.json tools/ui-scripts/drafting-images-site.png
# 2D drafting images and PDF underlays (mitcad#5219) in the build VM: the
# steps tools/ui-scripts/drafting-images.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-images.json: Drawing1 with a
# model space viewport), saved beside site.png and plan.pdf (an A4 sheet of
# tools/ui-scripts/drafting-images-plan.json plotted by mitcad-cli): the
# image and the page attached, clipped and faded at the command line, the
# sheet's viewport showing them and the sheet plotted.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-images-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-images'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-images.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The image and the PDF page beside the design.
Copy-Item (Join-Path $PSScriptRoot 'ui-scripts/drafting-images-site.png') (Join-Path $work 'site.png') -Force
$plan = Join-Path $work 'plan.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-images-plan.json') --save $plan
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the drawing of the PDF page was not made' }
& $Cli plot $plan (Join-Path $work 'plan.pdf')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the PDF page was not plotted' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-images.mitcad-ui'
Ui-StartApp 'drafting-images' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting images driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting images driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"undo":"Attach Image in the model space of Drawing1"' 'the image was attached'
Ui-ExpectLog '"undo":"Image Clip in the model space of Drawing1"' 'the image was clipped'
Ui-ExpectLog '"undo":"Attach PDF in the model space of Drawing1"' 'the PDF page was attached'
Ui-ExpectLog '"undo":"PDF Clip in the model space of Drawing1"' 'the PDF page was clipped'
Ui-ExpectLog '"undo":"Image Adjust in the model space of Drawing1"' 'the image was faded'
Ui-ExpectLog 'TestDriver: done' 'the drawing drew and plotted its image and PDF page'
# The plotted PDF holds the image as an image object (mitcad#5318).
$plotted = Join-Path $work 'images-plot.pdf'
if (-not (Select-String -Path $plotted -Pattern '/Subtype\s*/Image' -Quiet)) {
  Ui-Fail 'the plotted PDF holds no image'
}
Ui-StopApp
Write-Host 'PASS: drafting images'
