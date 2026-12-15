# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/ViewController.cpp app/view/ViewCube.cpp app/view/ViewCubeLabel.cpp
# check-all sources: app/view/PreferencesRestore.cpp tools/ui-scripts/cube-style.mitcad-ui
# The orientation cube's Style (mitcad#4774, GitHub mitcad/Mitcad#1638) in
# the build VM, as tools/ui-cube-style-test.sh on Linux: the shared steps
# tools/ui-scripts/cube-style.mitcad-ui on a new design, Floating.
# Preferences > Display > Style Plain drawn at once and put back by Cancel,
# saved with OK, over a white and a dark background, the hover on a face,
# an edge and a corner, Glass again as before, and a click on the top face
# in Plain still turning the view to Top.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cube-style-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cube-style'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'pictures'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_CHROME = 'floating'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_ORIENTATION_CUBE = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cube-style.mitcad-ui'
Ui-StartApp 'cube-style' @('--ui=qt', '--no-mcp', '--chrome=floating')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'cube style driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "cube style driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Orientation cube style plain' 'Plain drawn'
Ui-ExpectLog 'Orientation cube style glass' 'Glass drawn again'
Ui-ExpectLog 'Preferences: orientation cube style plain' 'Plain saved'
Ui-ExpectLog 'Preferences: orientation cube style glass' 'Glass saved again'
Ui-ExpectLog 'TestDriver: done' 'the orientation cube style'
foreach ($picture in @('light-glass', 'light-plain', 'dark-plain')) {
  $file = Join-Path $work "floating-$picture.png"
  if (-not (Test-Path $file) -or (Get-Item $file).Length -eq 0) { Ui-Fail "no picture $picture" }
}
Ui-StopApp
Write-Host 'PASS: orientation cube style'
