# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/OcctViewer.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-sheet-tab-menu.mitcad-ui tools/ui-scripts/drawing-sheet-tab-menu.json
# Right clicks on the drawing bar's sheet tabs (mitcad#3644, GitHub
# mitcad/Mitcad#1247) in the build VM, as
# tools/ui-drawing-sheet-tab-menu-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-sheet-tab-menu.mitcad-ui on a drawing of fourteen
# sheets (tools/ui-scripts/drawing-sheet-tab-menu.json), in the Floating and
# the Docked layout. The right click's press and release come before the
# menu request, as on Windows: the tab's menu alone opens, never the 3D
# view's menu behind the drawing; the tabs' scroll button and the drawing's
# name open none.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-sheet-tab-menu-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-sheet-tab-menu'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'tabs.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-sheet-tab-menu.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-sheet-tab-menu.mitcad-ui'

# The shared script in one layout.
function Run-Layout([string]$Layout) {
  Ui-StartApp "drawing-sheet-tab-menu-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "sheet tab menu driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sheet tab menu driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Drawing sheet menu: sheet 1: Rename' "the shown sheet's tab opened its menu ($Layout)"
  Ui-ExpectLog 'Drawing sheet menu: sheet 2: Rename' "another sheet's tab opened its menu ($Layout)"
  Ui-ExpectLog 'Drawing sheet menu: none' "the scroll button opened no menu ($Layout)"
  Ui-ExpectLog 'TestDriver: done' "no 3D view menu on the sheet tabs ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: right clicks on the drawing sheet tabs open the tab menu alone'
