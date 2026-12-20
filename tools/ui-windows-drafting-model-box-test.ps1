# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_snap.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/drafting/src/modify.rs core/drafting/src/pedit.rs core/drafting/src/select.rs core/model-api/src/drafting.rs
# check-all sources: tools/ui-scripts/drafting-model-box.mitcad-ui tools/ui-scripts/drafting-model-box.json
# Drawing and dimensioning a box on a drawing's Model tab as a user does
# (mitcad#5346): the steps tools/ui-scripts/drafting-model-box.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/drafting-model-box.json:
# a block, no drawing): Create Drawing, its Model tab ending Base View and
# disabling the sheet-only tools, the ribbon's Rectangle and Line and
# Polyline typed drawing three boxes by clicks, the ribbon's Dimension and
# Linear, Aligned, Angular and Ordinate typed dimensioning them by corners
# snapped and sides picked, each tied to its box, and Stretch moving the
# boxes' sides with the dimensions following; a slot drawn by Polyline
# with an arc segment, Radius, Diameter and Arc Length on the arc segment
# clicked, following it stretched (mitcad#5350).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-model-box-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-model-box'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'box.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-model-box.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-model-box.mitcad-ui'
Ui-StartApp 'drafting-model-box' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'drafting Model tab box driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting Model tab box driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing tool Rectangle runs rectangle in the model space' 'the ribbon''s Rectangle ran on the Model tab'
Ui-ExpectLog '"undo":"Rectangle in the model space of ' 'the rectangle drawn by clicks'
Ui-ExpectLog 'Drawing tool Dimension runs dim_linear in the model space' 'the ribbon''s Dimension ran on the Model tab'
Ui-ExpectLog '"undo":"Stretch in the model space of ' 'the boxes stretched'
Ui-ExpectLog '"undo":"Arc Length in the model space of ' 'the polyline''s arc segment dimensioned'
Ui-ExpectLog 'TestDriver: done' 'the boxes drawn and dimensioned, the dimensions following them'
Ui-StopApp
Write-Host 'PASS: drafting Model tab box'
