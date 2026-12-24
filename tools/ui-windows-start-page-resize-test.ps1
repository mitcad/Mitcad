# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/OcctViewer.cpp
# check-all sources: app/OcctViewerCubeNavigate.cpp app/OcctViewerCubePlace.cpp app/view/VersionWatermark.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/TestDriverEnvironment.cpp
# check-all sources: tools/ui-scripts/start-page-resize.mitcad-ui
# The window resized while the Start page shows (mitcad#6376, GitHub
# mitcad/Mitcad#1890) in the build VM, as
# tools/ui-start-page-resize-test.sh on Linux: the shared steps
# tools/ui-scripts/start-page-resize.mitcad-ui, in the Floating and the
# Docked layout: none of the view's controls (the orientation cube's Home,
# Pan and Zoom buttons) comes above the page while the window is resized,
# maximized and restored, and after New Design they show and work. The
# service session never exposes the window, so nothing is painted there:
# the steps read the order of the widgets at every turn of the event loop,
# not the pixels.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-page-resize-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-page-resize'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_START_PAGE = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-page-resize.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with the shared steps; the app ends with them.
function Run-Layout([string]$Name) {
  Ui-StartApp "start-page-resize-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: Start page on top: ' "${Name}: nothing above the Start page while the window is resized"
  Ui-ExpectLog 'TestDriver: done' "${Name}: the cube's buttons work after New Design"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: the Start page: nothing of the view above it while the window is resized'
