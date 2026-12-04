# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/view/ClickSelection.cpp app/view/ClickSelection.hpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# Click adds to the selection in the 3D view (mitcad#3242) in the build VM,
# as tools/ui-view-click-adds-test.sh on Linux: the shared steps
# tools/ui-scripts/view-click-adds.mitcad-ui on
# tools/ui-scripts/view-click-adds.json. Off a click replaces and Ctrl or
# Shift adds; on, plain clicks select both faces and remove a selected one,
# empty space and Esc clear; a window, a right click, Offset Plane's input
# and sketch mode keep their rules; off again, a click replaces.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-click-adds-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-click-adds'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# Settings of the run's own: it starts with the defaults.
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'view-click-adds.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/view-click-adds.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/view-click-adds.mitcad-ui'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog
Ui-StartApp 'view-click-adds' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'view click adds driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "view click adds driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Preferences: click adds to the selection in the 3D view on' 'the preference saved on'
Ui-ExpectLog 'Command Offset Plane cancelled' "Offset Plane's input kept its rule"
Ui-ExpectLog 'Preferences: click adds to the selection in the 3D view off' 'the preference saved off'
Ui-ExpectLog 'TestDriver: done' 'off, on, a window, a right click, a command, a sketch, off'
Ui-StopApp
Write-Host "PASS: Click adds to the selection in the 3D view"
