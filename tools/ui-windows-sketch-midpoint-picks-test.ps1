# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-midpoint-picks.mitcad-ui tools/ui-scripts/sketch-midpoint-picks.json
# A line's and an arc's midpoint picked in the constraint tools
# (mitcad#3356, GitHub mitcad/Mitcad#1049) on Windows, the shared input
# script tools/ui-scripts/sketch-midpoint-picks.mitcad-ui as
# tools/ui-sketch-midpoint-picks-test.sh runs it on Linux: Coincident takes
# a line's and an arc's midpoint, Horizontal/Vertical a line's; the model
# has the midpoint ids and no new point; the line and its end point are
# picked as before; Undo takes the last one back. Coincident's second pick
# at a line's middle is its midpoint and Midpoint joins two lines' or a
# line's and an arc's midpoints (mitcad#4629).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-midpoint-picks-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-midpoint-picks'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'midpoint-picks.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-midpoint-picks.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the sketch midpoint picks design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-midpoint-picks.mitcad-ui'
Ui-StartApp 'sketch-midpoint-picks' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch midpoint picks driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch midpoint picks driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added constraint coincident k' "Coincident takes the line's and the arc's midpoints"
Ui-ExpectLog 'on c3:mid, p8' "the line's midpoint and p8"
Ui-ExpectLog 'on c7:mid, p9' "the arc's midpoint and p9"
Ui-ExpectLog 'Coincident pick c3 refused: it is picked already' 'away from its middle the line is picked'
Ui-ExpectLog 'Coincident pick p1 refused: it is picked already' 'at its end the end point is picked'
Ui-ExpectLog ' on c18'"Horizontal/Vertical takes a line picked at its middle as the line (mitcad#3403)"
Ui-ExpectLog 'on p13, c12:mid' "Horizontal/Vertical takes a line's midpoint after a point"
Ui-ExpectLog 'on p19, c24:mid' "Coincident takes a line's midpoint after an end point (mitcad#4629)"
Ui-ExpectLog 'on c27:mid, c30:mid' "Coincident joins two lines' midpoints (mitcad#4629)"
Ui-ExpectLog 'on c34, c37' "Midpoint joins two lines' midpoints (mitcad#4629)"
Ui-ExpectLog 'on c40, c7' "Midpoint joins a line's and an arc's midpoints (mitcad#4629)"
Ui-ExpectLog 'TestDriver: done' 'the midpoint picks, the model checks and the undo ran'
Ui-StopApp
Write-Host 'PASS: sketch midpoint picks'
