# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewerCubePlace.cpp app/view/CubePlace.cpp app/view/ViewController.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/TestDriverWidgets.cpp
# check-all sources: tools/ui-scripts/cube-place.mitcad-ui tools/ui-scripts/cube-place-docked.mitcad-ui
# check-all sources: tools/ui-scripts/cube-place-keys.mitcad-ui tools/ui-scripts/cube-place-keys.json
# The orientation cube moved anywhere in the 3D view (mitcad#3347, GitHub
# mitcad/Mitcad#1117) in the build VM, as tools/ui-cube-place-test.sh on
# Linux, on a new design: the shared steps
# tools/ui-scripts/cube-place.mitcad-ui Floating (the handle's and Space's
# drags, the snap, a plain drag still orbiting, a clamp in a smaller window,
# the Command card pushing the cube off, Compact view only at the default
# place, Reset Cube Position), MitCad again with the place kept, then
# tools/ui-scripts/cube-place-docked.mitcad-ui Docked, then
# tools/ui-scripts/cube-place-keys.mitcad-ui Floating on a sketch with a
# block (tools/ui-scripts/cube-place-keys.json, mitcad#3453): Tab to the
# handle, its arrow keys, Delete and Backspace, Esc during a drag, Space
# with the Home button focused, Space held over the cube during Insert Block.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cube-place-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cube-place'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_ORIENTATION_CUBE = '1'
$env:MITCAD_TEST_WORK = $Out

# Floating.
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cube-place.mitcad-ui'
Ui-StartApp 'cube-place' @('--ui=qt', '--no-mcp', '--chrome=floating')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'cube place driver timed out (Floating)' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "cube place driver failed (exit code $exitCode, Floating)"
}
Ui-ExpectLog 'Orientation cube moved to bottom-left 0 0' 'the handle snapped the cube into the lower left'
Ui-ExpectLog 'Orientation cube move started by Space' 'Space held moved the cube'
Ui-ExpectLog 'Orientation cube place reset' 'Reset Cube Position'
Ui-ExpectLog 'TestDriver: done' 'the cube moved, kept clear of the cards and reset (Floating)'
Ui-StopApp

# MitCad again, without input: the place kept.
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-StartApp 'cube-place-again' @('--ui=qt', '--no-mcp', '--chrome=floating')
Ui-ExpectLog 'Orientation cube place: bottom-left 0,0; shown at ' 'after a restart the cube at the lower left'
Ui-StopApp

# Docked.
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cube-place-docked.mitcad-ui'
Ui-StartApp 'cube-place-docked' @('--ui=qt', '--no-mcp', '--chrome=docked')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'cube place driver timed out (Docked)' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "cube place driver failed (exit code $exitCode, Docked)"
}
Ui-ExpectLog 'Orientation cube moved to top-left 0 60' 'Docked: the handle moved the cube'
Ui-ExpectLog 'TestDriver: done' 'the cube moved and reset (Docked)'
Ui-StopApp

# The keyboard and the keys around the move (mitcad#3453), Floating, on a
# sketch with a block that mitcad-cli makes.
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'cube-place-keys.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cube-place-keys.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design for the keys was not made' }
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cube-place-keys.mitcad-ui'
Ui-StartApp 'cube-place-keys' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'cube place driver timed out (keys)' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "cube place driver failed (exit code $exitCode, keys)"
}
Ui-ExpectLog 'Orientation cube handle has the keyboard' 'Tab reached the handle'
Ui-ExpectLog 'Orientation cube moved by the keyboard to top-right 356 40' 'an arrow key moved the cube'
Ui-ExpectLog 'Orientation cube move cancelled' 'Esc during a drag put the cube back'
Ui-ExpectLog 'Insert Block turned to 90' 'with the tool field focused Space turned the block, not the cube'
Ui-ExpectLog 'TestDriver: done' 'the cube from the keyboard, Esc and Space beside other controls'
Ui-StopApp
Write-Host 'PASS: orientation cube place'
