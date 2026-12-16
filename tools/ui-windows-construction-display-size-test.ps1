# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/framework/CommandSession.cpp app/MainWindowOrigin.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp app/OcctViewer.cpp
# check-all sources: core/model/src/document/browser.rs core/model/src/document/datums.rs core/model-api/src/lib.rs
# A construction plane's and axis's Display Size and Keep Screen Size
# (mitcad#4634) in the build VM, as tools/ui-construction-display-size-test.sh
# on Linux: the shared steps tools/ui-scripts/construction-display-size.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/construction-display-size.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-construction-display-size-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-construction-display-size'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'construction-display-size.mitcad'
$output = Ui-Run $Cli 'run' (Join-Path $PSScriptRoot 'ui-scripts/construction-display-size.json') '--save' $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli run construction-display-size.json: $($output -join ' / ')" }

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_LOG_PICKS = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/construction-display-size.mitcad-ui'
Ui-StartApp 'construction-display-size' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'construction display size driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "construction display size driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Datum F2 drawn 5000 x 5000 mm (display_size)' "the panel's Display Size set the plane's size"
Ui-ExpectLog 'Keep Screen Size of Plane1: on' 'Keep Screen Size in the Browser row'
Ui-ExpectLog 'Datum F2 drawn 80 px on the screen' 'the plane drawn at a size on the screen'
Ui-ExpectLog 'Keep Screen Size of Plane1: off' 'Keep Screen Size switched off'
Ui-ExpectLog 'Keep Screen Size of Bracket Plane: on' "Keep Screen Size on a placed component's plane"
Ui-ExpectLog 'Datum F6 drawn 80 px on the screen' "a placed component's axis drawn at a size on the screen"
Ui-ExpectLog 'Datum F2 drawn 80 px on the screen (Keep Screen Size; 50000 mm when off)' 'Keep Screen Size with a Display Size'
Ui-ExpectLog 'Datum F2 drawn 50000 x 50000 mm (display_size)' 'the saved Display Size after reopening and switching off'
Ui-ExpectLog 'TestDriver: done' 'Display Size and Keep Screen Size'
Ui-StopApp
Write-Host 'PASS: construction display size'
