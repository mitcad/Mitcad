# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_region.rs core/drafting/src/command core/drafting/src/region.rs core/drafting/src/region core/drafting/src/inquiry.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-region.mitcad-ui tools/ui-scripts/drafting-region.json
# Boundary, Region, Subtract and Area of 2D drafting (mitcad#5218) in the
# build VM: the steps tools/ui-scripts/drafting-region.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-region.json:
# Drawing1 with a frame of lines around a circle and two circles on its
# sheet): Boundary makes regions of the frame's area and its island,
# Region makes regions of the two circles, Subtract takes the small one
# from the big one, Area reports the result's area.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-region-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-region'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-region.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-region.mitcad-ui'
Ui-StartApp 'drafting-region' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting region driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting region driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"undo":"Boundary in the paper space of Sheet1 of Drawing1"' 'Boundary made the regions as one undo step'
Ui-ExpectLog '"undo":"Region in the paper space of Sheet1 of Drawing1"' 'Region made regions of the circles as one undo step'
Ui-ExpectLog '"undo":"Subtract in the paper space of Sheet1 of Drawing1"' 'Subtract took the small region from the big one'
Ui-ExpectLog 'Panel Drafting result values: Area = 2513[.]27' 'the result''s area shown'
Ui-ExpectLog 'TestDriver: done' 'bounded, made, subtracted and measured'
Ui-StopApp
Write-Host 'PASS: drafting region'
