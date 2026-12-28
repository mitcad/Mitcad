# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewPaintLayer.cpp app/view/ViewPaintLayer.hpp app/view/PictureRows.hpp
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchOverlay.cpp app/sketch/SketchController.cpp
# check-all sources: tools/ui-scripts/sketch-dimension-undo-repaint.mitcad-ui tools/ui-scripts/sketch-dimension-undo-repaint.json
# Sketch Dimension on a fresh rectangle after an undo, while the view
# repaints (mitcad#4675, GitHub mitcad/Mitcad#1613: the view's repaint
# faulted on Windows while a rectangle's side was dimensioned after an undo
# of a dimension, at 125 % scaling) in the build VM, as
# tools/ui-sketch-dimension-undo-repaint-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-dimension-undo-repaint.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sketch-dimension-undo-repaint.json): a
# rectangle, Fit twice, a line made construction, Sketch Dimension placed
# and undone, another line, Sketch Dimension with 50 typed, the value
# dragged, and once more 25, Undo and 30 on another side.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-dimension-undo-repaint-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-dimension-undo-repaint'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# No orientation cube over the picks (the script says why).
Ui-Init $App $Out $QtBin @{ 'view/orientationCube' = 'false' }
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'undo-repaint.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-dimension-undo-repaint.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
# The reported setup's 125 % scaling.
$env:QT_SCALE_FACTOR = '1.25'
Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-dimension-undo-repaint.mitcad-ui'
Ui-StartApp 'sketch-dimension-undo-repaint' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'dimension after undo driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "dimension after undo driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added rectangle 40 x 20 mm at (0, 0)' 'a 40 x 20 rectangle'
Ui-ExpectLog 'Construction on: ' 'a line made construction'
Ui-ExpectLog ' = 50 mm' 'the bottom side dimensioned with 50 after an undo'
Ui-ExpectLog 'Moved dimension k' 'the dimension value dragged'
Ui-ExpectLog ' = 30 mm' 'the right side dimensioned with 30 after another undo'
Ui-ExpectLog 'TestDriver: done' 'Sketch Dimension after an undo, while the view repaints'
Ui-StopApp
Write-Host 'PASS: sketch dimension after undo while the view repaints'
