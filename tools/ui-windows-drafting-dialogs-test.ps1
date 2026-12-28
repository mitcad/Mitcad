# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/model-api/src/drafting_qselect_choices.rs core/model-api/src/drafting_select.rs core/model-api/src/drafting_images.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/registry.rs core/drafting/src/underlay.rs
# check-all sources: tools/ui-scripts/drafting-dialogs.mitcad-ui tools/ui-scripts/drafting-dialogs.json tools/ui-scripts/drafting-images-plan.json tools/ui-scripts/drafting-images-site.png
# The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453) in
# the build VM: the steps tools/ui-scripts/drafting-dialogs.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-dialogs.json),
# saved beside site.png and plan.pdf (tools/ui-scripts/drafting-images-plan.json
# plotted by mitcad-cli): Quick Select from the Drafting tab, typed and from
# the panel; Image Adjust from the drawing area's menu, typed and from the
# Properties section; PDF Adjust's Monochrome, and its Cancel. The look run
# (tools/ui-windows-drafting-look-test.ps1) pictures it in both themes.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-dialogs-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-dialogs'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-dialogs.json') --save $design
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
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-dialogs.mitcad-ui'
Ui-StartApp 'drafting-dialogs' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting dialogs driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting dialogs driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Quick Select dialog found 2 entities, 2 selected' 'the circles on one layer selected by the dialog'
Ui-ExpectLog 'Drafting dialog from the command line: qselect' 'qselect typed opened the dialog'
Ui-ExpectLog 'Image Adjust closed by Cancel: ' 'Cancel took the preview back'
Ui-ExpectLog 'Image Adjust kept: ' 'OK kept the values'
Ui-ExpectLog 'Drafting dialog from the command line: pdfadjust' 'pdfadjust typed opened the dialog'
Ui-ExpectLog 'TestDriver: done' 'the dialogs selected and adjusted, one undo step each'
Ui-StopApp
Write-Host 'PASS: drafting Quick Select and Image Adjust dialogs'
