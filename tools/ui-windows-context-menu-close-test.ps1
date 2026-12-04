# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/MainWindowStart.cpp app/framework/Dialogs.cpp app/DocumentFrame.cpp app/files/MainWindowFiles.cpp app/framework/TestDriverDocumentWindows.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/context-menu-close.mitcad-ui tools/ui-scripts/context-menu-close-last.mitcad-ui tools/ui-scripts/panel-message-top.json tools/ui-scripts/sketch-circle-size.json
# A design closed while its menu is open (mitcad#3341, GitHub
# mitcad/Mitcad#1122) in the build VM, as tools/ui-context-menu-close-test.sh
# on Linux, on a cube and a sketch that mitcad-cli makes, in the Floating
# layout: context-menu-close.mitcad-ui (File > Close, the tab's close
# button, File > Close with a sketch tool's own menu and a window's close
# button, each with the closing design's menu open: the menu closes with its
# design, no popup is left and the other design stays usable; then Exit with
# a design's menu open quits MitCad cleanly) and context-menu-close-last.mitcad-ui
# (Quit MitCad when the last design is closed on: File > Close of the only
# design with its menu and the menu's Solid submenu open quits MitCad
# cleanly).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-context-menu-close-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-context-menu-close'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'part.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/panel-message-top.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the cube was not made' }
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-circle-size.json') --save (Join-Path $work 'circles.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the sketch was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
Remove-Item Env:MITCAD_SESSION_LOG -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_DEBUG_LOG -ErrorAction SilentlyContinue

function File-Text([string]$Path) {
  $stream = [System.IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
  try { $reader = New-Object System.IO.StreamReader $stream; return $reader.ReadToEnd() } finally { $stream.Dispose() }
}

# One of the shared scripts, the app started on the cube in the Floating
# layout; each ends with MitCad quitting before the driver's end.
function Run-Script([string]$Name) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  $logs = Join-Path $script:UiOut "logs-$Name"
  Remove-Item -Recurse -Force $logs -ErrorAction SilentlyContinue
  $env:MITCAD_DEBUG_LOG_DIR = $logs
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "the driver timed out ($Name)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "MitCad failed ($Name, exit code $exitCode)"
  }
  $text = "$(Ui-LogText)"
  if ($text -match '(?m)^TestDriver: FAIL') { Ui-Fail "a failed driver step ($Name)" }
  if ($text.Contains('TestDriver: done')) { Ui-Fail "the driver reached its end: MitCad did not quit ($Name)" }
  Ui-ExpectLog 'Document windows closed: empty process registry' "MitCad quit ($Name)"
  $sessions = @(Get-ChildItem -Path $logs -Filter 'session-*.log' -ErrorAction SilentlyContinue)
  if ($sessions.Count -lt 1) { Ui-Fail "no session log in $logs ($Name)" }
  $last = @((File-Text $sessions[0].FullName) -split "`r?`n" | Where-Object { $_ }) | Select-Object -Last 1
  if (-not $last.StartsWith('--- The session ended: ')) { Ui-Fail "the session log's last line: '$last' ($Name)" }
  Write-Host "ok   the session ended cleanly ($Name)"
}

Run-Script 'context-menu-close'
$closed = Ui-CountLog '(?m)^Context menu closed: its design closed\r?$'
if ($closed -lt 4) { Ui-Fail "the open menu closed with its design $closed times, not at least 4" }
Write-Host "ok   the open menu closed with its design ($closed times)"
Ui-ExpectLog 'Document tab closed: ' "the tab's close button closed the design with its menu open"
Ui-ExpectLog 'TestDriver: closing the window ' "the window's close button closed the design with its menu open"
Ui-ExpectLog 'Orbit center cleared' "the other design's menu ran its choice after the closes"
Ui-StopApp
Run-Script 'context-menu-close-last'
Ui-ExpectLog 'Last design closed: quitting' 'the last design closed with its menu open, the preference on'
Ui-ExpectLog 'Context menu closed: its design closed' 'the open menu closed with the last design'
Ui-StopApp
Remove-Item Env:MITCAD_DEBUG_LOG_DIR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Write-Host 'PASS: a design closed with its menu open'
