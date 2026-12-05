# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/sketch/SketchOrigin.cpp
# check-all sources: app/commands/SketchPlaneCommands.cpp app/commands/SketchCommands.cpp app/framework/TestDriver.cpp tools/cli
# A sketch's origin chosen on its plane (mitcad#3445, follow-up of
# mitcad#3204) in the build VM, as tools/ui-sketch-origin-picks-test.sh on
# Linux: the shared steps tools/ui-scripts/sketch-origin-picks.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/sketch-origin-picks.json:
# a block whose top face lies away from the design's origin, a hole through
# it), in the Floating and the Docked layout. Create Sketch with the face
# and a corner selected starts the sketch at the corner, with the face and
# the hole's rim at the rim's center; Create Sketch at Face Center from the
# face's context menu at the face's center, where Mirror about the sketch's
# y axis and Circular Pattern's default center work; Redefine Sketch
# Plane's Face Center on and off and an Origin picked on the face move the
# previewed origin there, the picks going to Origin, not Plane.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-origin-picks-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-origin-picks'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$made = Join-Path $work 'sketch-origin-picks.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-origin-picks.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-origin-picks.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- $layout"
  $design = Join-Path $work "sketch-origin-picks-$layout.mitcad"
  Copy-Item $made $design -Force
  Ui-StartApp "sketch-origin-picks-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "sketch origin picks driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch origin picks driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'TestDriver: done' "every origin was where it was chosen ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: sketch origin picks'
