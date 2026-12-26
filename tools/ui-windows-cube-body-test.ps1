# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/CubeBody.cpp app/view/CubeBody.hpp app/view/ViewController.cpp
# check-all sources: app/view/CubeBodyKeep.cpp app/view/CubeBodyKeep.hpp app/view/CubeBodyChoice.cpp app/view/CubeBodyChoice.hpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp tools/ui-scripts/cube-body.mitcad-ui
# A body of the open design as the orientation cube (mitcad#5825,
# mitcad#5886) in the build VM, as tools/ui-cube-body-test.sh does on Linux,
# with the same shared steps (tools/ui-scripts/cube-body.mitcad-ui) on a new
# design of two boxes, in the Floating and the Docked layout: Use Body as
# Orientation Cube... and Restore Orientation Cube in the cube's menu; the
# chosen body's regions turn the view in the orthographic and the
# perspective view, at 150 % and at 75 % (hover, a click, a drag orbit, the
# menu); another body replaces it, its edit shows, Restore gives the cube
# back, a deleted body leaves its last copy; a body of a turned and moved
# component lies in the corner as the design shows it; another design's
# window and another design in the same window (mitcad#6049) show the same
# body until Restore (mitcad#6379).
# Each layout starts from its own empty settings, as on a first start.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cube-body-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cube-body'),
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
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cube-body.mitcad-ui'
  Ui-StartApp "cube-body-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "cube body driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "cube body driver failed (exit code $exitCode, $chrome)"
  }
  Ui-ExpectLog 'Orientation cube body choice canceled' "${chrome}: Cancel in the body dialog"
  Ui-ExpectLog 'Orientation cube body chosen: Body1' "${chrome}: Body1 in the cube's place"
  Ui-ExpectLog 'Orientation cube body chosen: Body2' "${chrome}: Body2 replaced it"
  Ui-ExpectLog 'Orientation cube restored (from the menu)' "${chrome}: Restore Orientation Cube"
  Ui-ExpectLog 'Orientation cube size 75 %' "${chrome}: the body at 75 %"
  Ui-ExpectLog 'Orientation cube hover front' "${chrome}: the body's front region hovered"
  Ui-ExpectLog 'Orientation cube body chosen: TurnedBody' "${chrome}: a body of a turned component"
  Ui-ExpectLog 'Orientation cube body extent: x 0.44, y 0.87, z 0.22' `
    "${chrome}: the turned component's body in the design's axes"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the steps completed"
  if ([regex]::IsMatch("$(Ui-LogText)", '(?m)^TestDriver: FAIL')) { Ui-Fail "${chrome}: a driver assertion failed" }
  Ui-StopApp
}
Write-Host 'PASS: a body as the orientation cube'
