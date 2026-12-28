# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowVisibility.cpp app/MainWindow.cpp
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/transparent-key.mitcad-ui tools/ui-scripts/transparent-key-restart.mitcad-ui
# check-all sources: tools/ui-scripts/transparent-key.json
# Transparent by a key (mitcad#7412) in the build VM, as
# tools/ui-transparent-key-test.sh on Linux, with Ctrl+T saved for Invert
# Visibility from before Transparent had a key: the shared steps
# tools/ui-scripts/transparent-key.mitcad-ui in the Floating layout, then
# tools/ui-scripts/transparent-key-restart.mitcad-ui in the Docked one on
# the same settings.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-transparent-key-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-transparent-key'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{ 'view.invert_visibility' = 'Ctrl+T' }
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'key.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/transparent-key.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work

function Run-Script([string]$Name, [string]$Chrome) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', "--chrome=$Chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(90000)) { Ui-Fail "the steps of $Name timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the steps of $Name failed (exit code $exitCode)"
  }
}

Run-Script 'transparent-key' 'floating'
Ui-ExpectLog 'Transparent: Body2, Part:1' 'Ctrl+T on a body and a component selected in the Browser'
Ui-ExpectLog 'Transparent: Body1' 'Ctrl+T on a face, an edge and a vertex selected in the view'
Ui-ExpectLog 'TestDriver: done' 'the earlier key, the selections, Undo and another key'

Run-Script 'transparent-key-restart' 'docked'
Ui-ExpectLog 'Transparent: Part:1' 'the key given is kept over a restart'
Ui-ExpectLog 'TestDriver: done' 'and cleared it does nothing'
Ui-StopApp
Write-Host 'PASS: Transparent key'
