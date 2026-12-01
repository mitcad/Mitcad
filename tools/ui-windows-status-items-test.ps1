# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/files/MainWindowFiles.cpp app/framework/CacheDiagnostics.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/status-items.mitcad-ui
# check-all sources: tools/ui-scripts/manage-commands.json
# The Docked status bar's three items in either layout (mitcad#2864, GitHub
# mitcad/Mitcad#919) on Windows, in the Floating and the Docked layout, as
# tools/ui-status-items-test.sh runs them on Linux: the shared steps
# tools/ui-scripts/status-items.mitcad-ui on two boxes that mitcad-cli
# makes, with Open in the current window: Recompute All's summary in the
# message band and the history, View > Message History with the band full,
# faded and cleared, and Help > Diagnostics with the renderer the 3D view
# logged.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-status-items-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-status-items'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# The setting documents/openInCurrentWindow (Open in the current window).
Ui-Init $App $Out $QtBin @{ 'documents/openInCurrentWindow' = 'true' }
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
foreach ($name in @('boxes.mitcad', 'other.mitcad')) {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/manage-commands.json') --save (Join-Path $work $name)
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design $name was not made" }
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/status-items.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- $layout"
  Ui-StartApp "status-items-$layout" @('--ui=qt', '--no-mcp', '--no-native-dialogs', "--chrome=$layout",
                                       '--open', (Join-Path $work 'boxes.mitcad'))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "$($layout): the status items driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($layout): the status items driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "$($layout): Recompute All's summary, Message History, Diagnostics"
  if ($layout -eq 'docked') {
    Ui-ExpectLog 'Message history button at' "docked: the status bar's history button is still there"
  }
  Ui-StopApp
}
Write-Host 'PASS: the status items in either layout'
