# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowSketchCancel.cpp app/MainWindowSketch3d.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp app/OcctViewer.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-hide-planes.mitcad-ui tools/ui-scripts/sketch-hide-planes.json
# Planes hidden while a sketch is edited (mitcad#3315, GitHub
# mitcad/Mitcad#1118) in the build VM, as tools/ui-sketch-hide-planes-test.sh
# on Linux: the shared steps tools/ui-scripts/sketch-hide-planes.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/sketch-hide-planes.json).
# Create Sketch's plane pick shows the origin planes; the open sketch draws
# neither the origin planes nor the construction plane, and keeps the
# origin's axes and point and the construction axis; Finish Sketch, Cancel
# Sketch and Esc draw the planes again. Edit Sketch hides them too. A 3D
# sketch keeps them and takes the construction plane in Symmetric's plane
# step. Preferences > Sketch > Hide planes while sketching turned off with a
# sketch open draws them at once; a new sketch's plane pick marks the
# construction plane under the pointer. No light bulb changes.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-hide-planes-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-hide-planes'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'planes.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-hide-planes.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-hide-planes.mitcad-ui'
Ui-StartApp 'sketch-hide-planes' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch hide planes driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch hide planes driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'View origin drawn: planes none; axes x, y, z; point origin' "an open sketch draws the origin's axes and point, not its planes"
Ui-ExpectLog 'Construction shown: Axis1' 'an open sketch keeps the construction axis, not the plane'
Ui-ExpectLog 'Sketch cancelled: ' 'Cancel Sketch draws the planes again'
Ui-ExpectLog 'Esc: ' 'Esc draws the planes again'
Ui-ExpectLog '3D sketch edit symmetric about {"construction":"F1"}: done' 'a 3D sketch takes the construction plane in its plane step'
Ui-ExpectLog 'Preferences: hide planes while sketching off' 'the preference turned off with a sketch open'
Ui-ExpectLog 'TestDriver: done' 'the planes are hidden while a sketch is edited and shown again after it'
Ui-StopApp
Write-Host 'PASS: sketch hide planes'
