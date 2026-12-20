# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_snap.rs core/drafting/src/command core/drafting/src/snap
# check-all sources: tools/ui-scripts/drafting-draw.mitcad-ui tools/ui-scripts/drafting-draw.json
# The 2D drafting draw commands (mitcad#4740) in the build VM: the steps
# tools/ui-scripts/drafting-draw.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-draw.json: Drawing1 with one A3 sheet
# and two crossing lines in its paper space): every draw command typed on
# the command line (Polyline with an arc, Polygon, Spline, Donut and the
# others) and a circle's center snapped to the lines' intersection, each
# one undo step, each picked back from the model.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-draw-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-draw'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-draw.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-draw.mitcad-ui'
Ui-StartApp 'drafting-draw' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting draw driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting draw driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Polyline in the paper space of Sheet1 of Drawing1' 'Polyline drew one undo step'
Ui-ExpectLog 'Ellipse in the paper space of Sheet1 of Drawing1' 'Ellipse drew one undo step'
Ui-ExpectLog 'Drafting snap click: intersection at 70,100' 'the circle''s center snapped to the intersection'
Ui-ExpectLog 'TestDriver: done' 'the sheet took the drawn entities'
Ui-StopApp
Write-Host 'PASS: drafting draw'
