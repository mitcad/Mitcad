# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/drafting-ribbon.mitcad-ui tools/ui-scripts/drafting-ribbon.json
# The Model tab's ribbon of 2D drafting (mitcad#5348) in the build VM: the
# steps tools/ui-scripts/drafting-ribbon.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-ribbon.json): the Model tab
# shows the Drafting tab with its groups, Line and Rectangle draw from their
# buttons by picks, and a sheet's tab brings the sheet's two tabs back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-ribbon-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-ribbon'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-ribbon.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The screenshots' folder, with forward slashes.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
# With the labels the Model tab's Draw folds to one button in session 0's
# 1024 px desktop, and Line and Rectangle have no buttons of their own to
# click, as in tools/ui-windows-drafting-sheet-ribbon-test.ps1.
Ui-IconsOnly
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-ribbon.mitcad-ui'
Ui-StartApp 'drafting-ribbon' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting ribbon driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting ribbon driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Ribbon groups of DRAFTING: CLOSE DRAWING, DRAW, MODIFY, ANNOTATE, LAYERS, BLOCKS' "the Model tab's ribbon shows its groups"
Ui-ExpectLog 'Drafting command from the toolbar: line' "Line's button started the command"
Ui-ExpectLog 'Drafting command from the toolbar: rectangle' "Rectangle's button started the command"
Ui-ExpectLog 'TestDriver: done' "the line and the rectangle were drawn and the sheet's ribbon came back"
Ui-StopApp
Write-Host "PASS: the drawing Model tab's ribbon"
