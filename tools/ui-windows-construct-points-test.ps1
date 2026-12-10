# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/commands/PlaceInputs.cpp app/sketch/Sketch3dSnaps.cpp app/sketch/Sketch3dModel.cpp app/MainWindow.cpp app/MainWindowNoticeHover.cpp app/framework/NoticePlaces.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/construct-points.mitcad-ui tools/ui-scripts/construct-points.json
# Construction points for cabling and piping (mitcad#3999, the panels of
# mitcad#3953) in the build VM, as tools/ui-construct-points-test.sh on
# Linux: the shared steps tools/ui-scripts/construct-points.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/construct-points.json):
# Point Offset from Plane or Face on an origin plane, a construction plane,
# a planar face and a curved face with Offset 0 and either sign; Points
# from Coordinates cancelled, refused with an invalid row, three rows as
# one undo step and two along a turned Coordinate System; a 3D sketch line
# linked to two construction points by picking them.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-construct-points-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-construct-points'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'construct-points.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/construct-points.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/construct-points.mitcad-ui'
Ui-StartApp 'construct-points' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(480000)) { Ui-Fail 'construction points driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "construction points driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Point Offset from Plane or Face: on the curved face face F2:side0 of F2.b0' 'a curved face takes the point where it was clicked'
Ui-ExpectLog 'Points from Coordinates: 3 features added as one undo step' 'three rows gave three points in one undo step'
Ui-ExpectLog 'Points from Coordinates: 2 features added as one undo step' 'two rows along the coordinate system'
Ui-ExpectLog '3D sketch snap: Linked Point: construction point Point5' 'the 3D sketch offers a construction point as a linked point'
Ui-ExpectLog 'TestDriver: done' 'the construction points'
Ui-StopApp
Write-Host 'PASS: Point Offset from Plane or Face, Points from Coordinates and a 3D sketch line linked to construction points'
