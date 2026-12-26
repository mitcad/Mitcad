# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_spline.rs core/drafting/src/command core/drafting/src/spline_edit.rs core/drafting/src/spline_edit core/drafting/src/grips.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-spline-edit.mitcad-ui tools/ui-scripts/drafting-spline-edit.json
# Edit Spline of 2D drafting (mitcad#5220) in the build VM: the steps
# tools/ui-scripts/drafting-spline-edit.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-spline-edit.json: Drawing1
# with a spline through four fit points in its model space): a fit point
# added by Edit Spline and moved by its grip, the spline closed and
# converted to a polyline, each command one undo step.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-spline-edit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-spline-edit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-spline-edit.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-spline-edit.mitcad-ui'
Ui-StartApp 'drafting-spline-edit' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting spline edit driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting spline edit driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"undo":"Edit Spline in the model space of Drawing1"' 'Edit Spline added a fit point as one undo step'
Ui-ExpectLog 'Drafting selection shown: 1 selected, 5 grips, 1 drawn' 'the spline''s five fit points are its grips'
Ui-ExpectLog 'Drafting grip edit at 27,20 (fit)' 'the new fit point''s grip started Grip Edit'
Ui-ExpectLog '"undo":"Grip Edit in the model space of Drawing1"' 'the grip moved the fit point'
Ui-ExpectLog 'TestDriver: model text entity.type = LWPOLYLINE' 'the closed spline became a polyline'
Ui-ExpectLog 'TestDriver: done' 'a fit point added, moved, the spline closed and converted'
Ui-StopApp
Write-Host 'PASS: drafting spline edit'
