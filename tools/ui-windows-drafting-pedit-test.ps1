# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_pedit.rs core/drafting/src/command core/drafting/src/pedit.rs core/drafting/src/grips.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-pedit.mitcad-ui tools/ui-scripts/drafting-pedit.json
# Edit Polyline and the polyline grips of 2D drafting (mitcad#5221) in the
# build VM: the steps tools/ui-scripts/drafting-pedit.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-pedit.json:
# Drawing1 with an open polyline in its model space): the polyline closed,
# a vertex inserted and a segment widened by Edit vertex, a vertex added by
# its grip, spline-fit and decurved.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-pedit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-pedit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-pedit.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-pedit.mitcad-ui'
Ui-StartApp 'drafting-pedit' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting pedit driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting pedit driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting mark at 30,25' 'Edit vertex marked the inserted vertex'
Ui-ExpectLog '"undo":"Edit Polyline in the model space of Drawing1"' 'Edit Polyline was one undo step'
Ui-ExpectLog 'TestDriver: model text entity.vertices.2.start_width = 2' 'the segment after the new vertex widened'
Ui-ExpectLog 'TestDriver: model text entity.vertices.1.at = [25,5]' 'a vertex added by its grip'
Ui-ExpectLog 'TestDriver: model text entity.curve.fit = cubic' 'the polyline spline-fit'
Ui-ExpectLog 'TestDriver: model text entity.vertices.4.at = [40,40]' 'Decurve gave the frame back'
Ui-ExpectLog 'TestDriver: done' 'closed, edited by vertex and grip, fitted and decurved'
Ui-StopApp
Write-Host 'PASS: drafting pedit'
