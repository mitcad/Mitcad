# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/ModelShapes.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-show-points.mitcad-ui tools/ui-scripts/sketch-show-points-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-show-points.json app/sketch/PointMarkers.cpp app/sketch/PointMarkers.hpp
# Sketch point markers (mitcad#1705, mitcad#1764; off by default since
# mitcad#3625) in the build VM, as tools/ui-sketch-show-points-test.sh on
# Linux: the shared steps on the design that mitcad-cli makes
# (tools/ui-scripts/sketch-show-points.json: two 2D sketches and a 3D
# sketch). First start, from settings whose old saved Show points is true
# (tools/ui-scripts/sketch-show-points.mitcad-ui): no sketch draws point
# markers, the 3D sketch's points still take the hover and the Line tool's
# snap, the edited 2D sketch's still take the hover, a drag and a
# selection; the Sketch Palette's Show points draws every sketch's markers
# for the rest of the session; Preferences > Sketch > Show sketch points
# turned on with a sketch open checks the palette's box again at once.
# Second start (sketch-show-points-restart.mitcad-ui): kept, every marker
# drawn and the palette checked; turned off in Preferences, none.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-show-points-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-show-points'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'points.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-show-points.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The palette's Show points as it was saved before mitcad#3625: true no
# longer turns the markers on.
Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @('[sketch]', 'showPoints=true')
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# Run-Script name: the shared script from its start to its end.
function Run-Script([string]$Name) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "sketch show points driver timed out ($Name)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch show points driver failed ($Name, exit code $exitCode)"
  }
}

Write-Host '=== First start'
Run-Script 'sketch-show-points'
Ui-ExpectLog 'TestDriver: sketch F3 point markers: 0 drawn,' 'by default a 3D sketch draws no point markers'
Ui-ExpectLog '3D sketch hover ball: p2' 'a hidden 3D sketch point shows under the pointer'
Ui-ExpectLog '3D sketch snap: Point: p1 at' 'the Line tool snaps to a hidden 3D sketch point'
Ui-ExpectLog 'Sketch Sketch1 opens with Show points off' 'by default Sketch1 opens with Show points off'
Ui-ExpectLog '0 markers over them' 'a hidden end point shows under the pointer'
Ui-ExpectLog 'TestDriver: sketch F2 point markers: 0 drawn,' 'another shown sketch keeps its points hidden'
Ui-ExpectLog 'Show points on' 'the palette draws the points'
Ui-ExpectLog 'Sketch Sketch1 opens with Show points on' 'the palette holds for the session'
Ui-ExpectLog 'Preferences: show sketch points on' 'the preference turned on in Preferences > Sketch'
Ui-ExpectLog 'Preferences: show center points off' 'Show center points turned off; with Show points on every point stays drawn'
Ui-ExpectLog 'TestDriver: done' 'Show points off by default, the palette for the session, the preference'

Write-Host '=== Second start'
Run-Script 'sketch-show-points-restart'
Ui-ExpectLog 'Sketch Sketch1 opens with Show points on' 'the preference on is the start state after a restart'
Ui-ExpectLog 'Preferences: show sketch points off' 'the preference turned off'
Ui-ExpectLog 'Preferences: show center points on' 'Show center points turned on again: the finished sketch draws its centre'
Ui-ExpectLog 'TestDriver: done' 'kept across the restart; off hides the markers at once'
Ui-StopApp
Write-Host 'PASS: sketch show points'
