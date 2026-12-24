# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/view_links.rs core/model-api/src/drafting_viewports.rs core/drafting/src/units.rs
# check-all sources: tools/ui-scripts/drawing-links-6174.mitcad-ui tools/ui-scripts/drawing-links-6174.json
# Linked leaders, offsets and views placed by a point (mitcad#6174): the
# shared input script tools/ui-scripts/drawing-links-6174.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drawing-links-6174.json: an
# A3 sheet with a cylinder's front view and a plan in feet and inches at
# 1:50, a symbol beside the plan in the model space): Plot to Sheet's Base
# Point and Place by Point previewed and placed on the centerline, a Linked
# Leader, a View Offset of 12'6" typed, Edit Link's Distance and Remove, and
# Esc changing nothing.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-links-6174-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-links-6174'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'links.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-links-6174.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-links-6174.mitcad-ui'
Ui-StartApp 'drawing-links-6174' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'drawing links driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drawing links driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'placed: view 3 at 352.7,' 'the base point placed on the centerline'
Ui-ExpectLog 'Drawing placebypoint finished' 'a view placed by its point on the centerline'
Ui-ExpectLog 'Drawing linkedleader finished' 'a linked leader made by clicks and a typed text'
Ui-ExpectLog 'Drawing viewoffset finished' 'an offset of 12 feet 6 inches'
Ui-ExpectLog 'Drawing editlink finished' 'the offset changed and removed'
Ui-ExpectLog 'TestDriver: done' 'leaders, offsets and views placed by a point'
Ui-StopApp
Write-Host 'PASS: drawings: leaders, offsets and views placed by a point'
