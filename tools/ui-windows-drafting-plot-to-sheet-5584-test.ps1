# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp app/icons tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_dxf.rs core/drafting/src/dxf/viewports.rs
# check-all sources: tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui tools/ui-scripts/drafting-plot-to-sheet-5584.json
# The model space on a sheet (mitcad#5584): the shared input script
# tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drafting-plot-to-sheet-5584.json:
# one A3 sheet with a base view, an empty model space): a 200 x 100 rectangle drawn on the
# Model tab, Plot to Sheet cancelled, then its area placed at 1:10 (a
# 20 x 10 frame where it was placed), Model Space View fitting the model
# into a frame drawn by two corners, and its panel's Scale set to 1:5.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-plot-to-sheet-5584-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-plot-to-sheet-5584'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'plot.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-plot-to-sheet-5584.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui'
Ui-StartApp 'drafting-plot-to-sheet-5584' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'plot to sheet driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "plot to sheet driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing plot to sheet cancelled' 'Plot to Sheet cancelled with Esc'
Ui-ExpectLog 'at 150,150, scale 1:10, frame 140,145 to 160,155' 'the area placed at 1:10'
Ui-ExpectLog 'at 300,125, scale 1:2, frame 250,100 to 350,150' 'Model Space View fitted into its frame'
Ui-ExpectLog 'edited: scale 1:5, window 0,0 to 200,100' 'the Scale of its panel set'
Ui-ExpectLog 'Drawing plot to sheet: no area picked, the extents 0,0 to 200,100 taken on sheet 1' 'the whole drawing taken when no area was picked'
Ui-ExpectLog ', scale 1:20, frame ' 'the whole drawing placed by a click at 1:20'
Ui-ExpectLog 'at 305,205, scale 1:1, frame 205,155 to 405,255' 'Model Space View at 1:1 holds the whole drawing'
Ui-ExpectLog 'TestDriver: done' 'the model space put on a sheet and its view edited'
Ui-StopApp
Write-Host 'PASS: drafting: the model space on a sheet'
