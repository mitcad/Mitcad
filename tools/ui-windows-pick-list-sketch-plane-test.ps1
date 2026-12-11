# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/view/PickListView.cpp app/framework/TestDriverPicks.cpp tools/cli
# A plane chosen from the view's pick list while Create Sketch waits for one
# (mitcad#3340) in the build VM, as tools/ui-pick-list-sketch-plane-test.sh
# on Linux: the shared steps tools/ui-scripts/pick-list-sketch-plane.mitcad-ui
# on the design that mitcad-cli makes
# (tools/ui-scripts/pick-list-sketch-plane.json: a body over the origin
# planes, Plane1 inside it), in the Floating and the Docked layout. A click
# over XY sketches on XY, which the view draws over the body's top face while
# the pick lasts (mitcad#4299); a press held there lists the face and the
# planes behind it; the XY row and
# Plane1's start one sketch each on that plane, the face's row one on the
# face, and with the body Transparent the XY row one sketch and, in Create
# 3D Sketch, one 3D sketch on XY.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-pick-list-sketch-plane-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-pick-list-sketch-plane'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$made = Join-Path $work 'pick-list-sketch-plane.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/pick-list-sketch-plane.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/pick-list-sketch-plane.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- $layout"
  $design = Join-Path $work "pick-list-sketch-plane-$layout.mitcad"
  Copy-Item $made $design -Force
  Ui-StartApp "pick-list-sketch-plane-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "pick list sketch plane driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "pick list sketch plane driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'TestDriver: done' "every listed support started one sketch ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: pick list sketch plane'
