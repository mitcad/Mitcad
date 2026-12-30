# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewPanes.cpp app/view/ViewPaneCameras.cpp app/MainWindowViewPanes.cpp app/framework/FloatingLayout.cpp app/sketch/Sketch3dController.cpp app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dEditing.cpp app/framework/TestDriver.cpp tools/cli
# Multiple Viewports of a 3D sketch (mitcad#7663) in the build VM, as
# tools/ui-sketch3d-viewports-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch3d-viewports.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sketch3d-viewports.json), in the
# Floating layout and in the Docked one. The view moves between the
# viewports with its OpenGL context, which each platform composes in its
# own way.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch3d-viewports-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch3d-viewports'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch3d-viewports.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  $work = Join-Path (Join-Path $script:UiOut 'files') $layout
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'sketch3d-viewports.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch3d-viewports.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${layout}: the design was not made" }
  $env:MITCAD_TEST_WORK = $work
  Ui-StartApp "sketch3d-viewports-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${layout}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Undo: Drag in 3DSketch1' "${layout}: the drag over the divider was one undo step"
  Ui-ExpectLog 'Undo: Move in 3DSketch1' "${layout}: the move picked in two viewports was one undo step"
  Ui-ExpectLog 'TestDriver: done' "${layout}: the 3D sketch was edited in four viewports"
  Ui-StopApp
}
Write-Host 'PASS: A 3D sketch was edited in four viewports, Floating and Docked'
