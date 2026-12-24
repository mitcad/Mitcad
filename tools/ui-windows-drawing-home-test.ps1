# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowStart.cpp app/MainWindowDocks.cpp app/files/StartPage.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/framework/Ribbon.cpp
# check-all sources: app/framework/TitleBar.cpp app/framework/FloatingLayout.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-home.mitcad-ui tools/ui-scripts/drawing-home.json
# Home while a drawing or a cut sheet is open (mitcad#6381) in the build
# VM, as tools/ui-drawing-home-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-home.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drawing-home.json), in the Floating and the
# Docked layout: Home closes the drawing and shows the Start page, the
# design's tab leads back to the 3D view.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-home-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-home'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'home.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-home.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-home.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with the shared steps; the app ends with them.
function Run-Layout([string]$Name) {
  Ui-StartApp "drawing-home-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: Home leads from a drawing and a cut sheet to the Start page, the design's tab back"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: Home shows the Start page while a drawing is open'
