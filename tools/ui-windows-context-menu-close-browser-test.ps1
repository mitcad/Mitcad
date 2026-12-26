# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/DocumentFrame.cpp app/framework/Dialogs.cpp app/framework/MenuSort.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp app/framework/TestDriver.cpp app/framework/TestDriverPointer.cpp app/framework/TestDriverDocumentWindows.cpp tools/cli tools/ui-scripts/context-menu-close-browser.mitcad-ui tools/ui-scripts/context-menu-fits.json tools/ui-scripts/context-menu-fits-bracket.json tools/ui-scripts/panel-message-top.json tools/ui-scripts/sketch-circle-size.json
# A design closed while a menu of its Browser or its timeline is open
# (mitcad#6568, GitHub mitcad/Mitcad#1923) in the build VM, in the Floating
# layout: the shared script of tools/ui-context-menu-close-browser-test.sh
# on designs that mitcad-cli makes.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-context-menu-close-browser-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-context-menu-close-browser'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$cliPath = (Resolve-Path $Cli).Path
# Bracket.mitcad before menus.mitcad, which links it from its folder.
Push-Location $work
foreach ($made in @(@('panel-message-top', 'part'), @('sketch-circle-size', 'circles'),
                    @('context-menu-fits-bracket', 'Bracket'), @('context-menu-fits', 'menus'))) {
  & $cliPath run (Join-Path $PSScriptRoot "ui-scripts/$($made[0]).json") --save (Join-Path $work "$($made[1]).mitcad")
  if ($LASTEXITCODE -ne 0) { Pop-Location; Ui-Fail "$($made[1]).mitcad was not made" }
}
Pop-Location
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
Remove-Item Env:MITCAD_SESSION_LOG -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_DEBUG_LOG -ErrorAction SilentlyContinue

function File-Text([string]$Path) {
  $stream = [System.IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
  try { $reader = New-Object System.IO.StreamReader $stream; return $reader.ReadToEnd() } finally { $stream.Dispose() }
}

$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/context-menu-close-browser.mitcad-ui'
$logs = Join-Path $script:UiOut 'logs'
Remove-Item -Recurse -Force $logs -ErrorAction SilentlyContinue
$env:MITCAD_DEBUG_LOG_DIR = $logs
Ui-StartApp 'context-menu-close-browser' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open',
                                           (Join-Path $work 'part.mitcad'))
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) { Ui-Fail "MitCad failed (exit code $exitCode)" }
$text = "$(Ui-LogText)"
if ($text -match '(?m)^TestDriver: FAIL') { Ui-Fail 'a failed driver step' }
if ($text.Contains('TestDriver: done')) { Ui-Fail 'the driver reached its end: MitCad did not quit' }
Ui-ExpectLog 'Document windows closed: empty process registry' 'MitCad quit with a Browser menu open'
Ui-ExpectLog 'Document tab closed: ' "the tab's close button closed the design with its Link submenu open"
Ui-ExpectLog 'TestDriver: closing the window ' "the window's close button closed the design with its submenu open"
$sessions = @(Get-ChildItem -Path $logs -Filter 'session-*.log' -ErrorAction SilentlyContinue)
if ($sessions.Count -lt 1) { Ui-Fail "no session log in $logs" }
$last = @((File-Text $sessions[0].FullName) -split "`r?`n" | Where-Object { $_ }) | Select-Object -Last 1
if (-not $last.StartsWith('--- The session ended: ')) { Ui-Fail "the session log's last line: '$last'" }
Write-Host 'ok   the session ended cleanly'
Ui-StopApp
Remove-Item Env:MITCAD_DEBUG_LOG_DIR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Write-Host 'PASS: a design closed with a Browser or timeline menu open'
