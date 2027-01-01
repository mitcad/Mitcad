# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/framework/EndingStep.hpp
# check-all sources: app/MainWindow.cpp app/DocumentFrame.cpp app/ViewerVisibility.cpp app/WindowManager.cpp
# check-all sources: app/commands/SheetCommands.cpp app/commands/InspectCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/command-tab-sync.mitcad-ui tools/ui-scripts/command-tab-sync-sheet.json
# check-all sources: tools/ui-scripts/command-tab-sync-post.json
# Commands that start or end while something fails or still computes, beside a
# second design's tab (mitcad#8175, GitHub mitcad/Mitcad#2182, reported on
# Windows), as tools/ui-command-tab-sync-test.sh on Linux: the shared steps
# tools/ui-scripts/command-tab-sync.mitcad-ui, Floating, then Docked.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-command-tab-sync-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-command-tab-sync'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{} -StepPause 0
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# Forward slashes, as the app writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/command-tab-sync.mitcad-ui'

foreach ($chrome in 'floating', 'docked') {
  Write-Host "--- $chrome"
  $before = @{}
  foreach ($name in 'sheet', 'post') {
    $design = Join-Path $work "$name.mitcad"
    & $Cli run (Join-Path $PSScriptRoot "ui-scripts/command-tab-sync-$name.json") --save $design
    if ($LASTEXITCODE -ne 0) { Ui-Fail "$name.mitcad was not made" }
    $before[$name] = (Get-FileHash $design).Hash
  }
  Ui-StartApp "command-tab-sync-$chrome" @('--ui=qt', '--no-mcp', '--no-native-dialogs', "--chrome=$chrome", '--open', (Join-Path $work 'sheet.mitcad'))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${chrome}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the driver failed (exit code $exitCode): $(Ui-LastLineWith 'TestDriver: FAIL' -Start)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: every command ended, every sign of the design agreed"
  if ((Get-FileHash (Join-Path $work 'sheet.mitcad')).Hash -ne $before['sheet']) {
    Ui-Fail "${chrome}: the sheet, never saved, changed on disk"
  }
  if ((Get-FileHash (Join-Path $work 'post.mitcad')).Hash -eq $before['post']) {
    Ui-Fail "${chrome}: Ctrl+S did not write the post"
  }
}

Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows commands that end beside another design'
