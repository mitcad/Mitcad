# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/view/VersionWatermark.cpp
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/OcctViewer.cpp
# check-all sources: app/OcctViewerCubeNavigate.cpp app/OcctViewerCubePlace.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/TestDriverEnvironment.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-resize.mitcad-ui tools/ui-scripts/drawing-blank-sheet.json
# The window resized while a drawing is open (mitcad#6380) in the build VM,
# as tools/ui-drawing-resize-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-resize.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drawing-blank-sheet.json), in the Floating and
# the Docked layout: none of the orientation cube's controls comes above
# the drawing while the window is resized, maximized and restored, the
# version watermark stays above the sheet, the controls work after Close
# Drawing, and a drawing made from the Start page opens. The service
# session never exposes the window, so nothing is painted there: the steps
# read the order of the widgets at every turn of the event loop, not the
# pixels.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-resize-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-resize'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'resize.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-blank-sheet.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-resize.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with the shared steps; the app ends with them.
function Run-Layout([string]$Name) {
  Ui-StartApp "drawing-resize-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: Drawing on top: ' "${Name}: nothing above the drawing while the window is resized"
  Ui-ExpectLog 'TestDriver: done' "${Name}: the cube's buttons work after Close Drawing, a drawing opens from the Start page"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: the drawing: nothing of the view above it while the window is resized'
