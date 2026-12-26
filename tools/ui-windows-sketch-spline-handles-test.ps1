# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-spline-handles.mitcad-ui tools/ui-scripts/sketch-spline-handles.json
# A Fit Point Spline's tangent handles picked in Sketch Dimension and the
# constraint tools (mitcad#3619, cloud report #1259) on Windows, the shared
# input script tools/ui-scripts/sketch-spline-handles.mitcad-ui as
# tools/ui-sketch-spline-handles-test.sh runs it on Linux: a handle's
# length and angle, one handle level, two handles equal; the sketch fully
# constrained without construction lines; Undo and Redo; a handle's tip on a
# point, a handle as long as a line and the tip's distance from a line
# (mitcad#6707). In the Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-spline-handles-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-spline-handles'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'spline-handles.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-spline-handles.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the sketch spline handles design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-spline-handles.mitcad-ui'
# The shared script in one layout.
function Run-Layout([string]$Layout) {
  Ui-StartApp "sketch-spline-handles-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "sketch spline handles driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch spline handles driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog ' handle_length d' "Sketch Dimension takes a handle's length ($Layout)"
  Ui-ExpectLog ' on c4:p1:after' "Horizontal/Vertical takes one handle ($Layout)"
  Ui-ExpectLog ' handle_angle d' "Sketch Dimension takes a handle's angle to a line ($Layout)"
  Ui-ExpectLog ' on c4:p2:after, c4:p1:after' "Equal takes two handles ($Layout)"
  Ui-ExpectLog ' on c4:p3:before, p10' "Coincident takes a handle's tip and a point ($Layout)"
  Ui-ExpectLog ' on c4:p3:before, c13' "Equal takes a handle and a line ($Layout)"
  Ui-ExpectLog ' point_line_distance d' "Sketch Dimension takes a tip's distance from a line ($Layout)"
  Ui-ExpectLog 'TestDriver: done' "the handle picks, the model checks and the undo ran ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: sketch spline handles'
