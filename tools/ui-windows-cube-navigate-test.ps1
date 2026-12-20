# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/OcctViewerCubeNavigate.cpp app/OcctViewerCubePlace.cpp
# check-all sources: app/view/Navigation.hpp app/view/ViewCube.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverNavigation.cpp
# check-all sources: app/platform/PrecisionTouchpad.hpp app/platform/PrecisionTouchpadReports.hpp
# check-all sources: app/icons/view-pan.svg app/icons/view-zoom.svg
# check-all sources: tools/ui-scripts/cube-navigate.mitcad-ui tools/ui-scripts/cube-navigate-docked.mitcad-ui
# The orientation cube's Pan and Zoom controls (mitcad#3794, mitcad#3947,
# GitHub mitcad/Mitcad#1307) and the default mapping's two-finger pan (GitHub
# mitcad/Mitcad#1312) in the build VM, as tools/ui-cube-navigate-test.sh
# does on Linux, with the same shared steps on the demo block:
#   - Floating (tools/ui-scripts/cube-navigate.mitcad-ui): both controls in
#     the corner in oblique and face views, clear of Home, the arrows and
#     the handle; drags of Pan and Zoom through the window, a click, a
#     release far away; each case through application events (mappings,
#     speeds, cut-off and lost releases) and the default mapping's
#     two-finger pan (on Windows, as on Linux, a recognized touchpad's
#     scroll pans in Middle pan); Cube Size 75 % and 150 %; the Command
#     card; a narrow and a wide window; Compact view nested and its fallback
#     (switched in the Settings window, which saves at once); the cube moved
#     to the lower left and reset;
#   - Docked (tools/ui-scripts/cube-navigate-docked.mitcad-ui): the same
#     controls, drags, a click, 150 % and the moved cube.
# Each layout starts from its own empty settings, as on a first start.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cube-navigate-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cube-navigate'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

foreach ($chrome in @('floating', 'docked')) {
  Write-Host "--- $chrome"
  # Settings of the layout's own: Ui-Init starts them empty.
  Ui-Init $App $Out $QtBin @{}
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_LOG_ORIENTATION_CUBE = '1'
  $env:MITCAD_TEST_WORK = Join-Path $script:UiOut $chrome
  New-Item -ItemType Directory -Force $env:MITCAD_TEST_WORK | Out-Null
  if ($chrome -eq 'floating') {
    $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cube-navigate.mitcad-ui'
  } else {
    $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cube-navigate-docked.mitcad-ui'
  }
  Ui-StartApp "cube-navigate-$chrome" @('--ui=qt', '--no-mcp', '--demo', "--chrome=$chrome")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "cube navigate driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "cube navigate driver failed (exit code $exitCode, $chrome)"
  }
  Ui-ExpectLog 'Orientation cube Pan control moved the view' "${chrome}: a drag of Pan moved the view"
  Ui-ExpectLog 'Orientation cube Zoom control moved the view' "${chrome}: a drag of Zoom moved the view"
  Ui-ExpectLog 'Cube navigate controls: Pan panned in three mappings' `
    "${chrome}: the controls' cases through application events"
  if ($chrome -eq 'floating') {
    Ui-ExpectLog 'Default touchpad pan: a recognized two-finger scroll panned' `
      'the default mapping two-finger pan and the wheel zoom'
    Ui-ExpectLog 'Preferences: compact view on' 'Compact view switched on in the Settings window'
    Ui-ExpectLog 'Preferences: compact view off' 'Compact view switched off again'
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the steps completed"
  if ([regex]::IsMatch("$(Ui-LogText)", '(?m)^TestDriver: FAIL')) { Ui-Fail "${chrome}: a driver assertion failed" }
  Ui-StopApp
}
Write-Host 'PASS: orientation cube Pan and Zoom controls'
