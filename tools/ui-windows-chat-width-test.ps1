# SPDX-License-Identifier: MIT
# check-all sources: app/agent/MainWindowChat.cpp app/framework/GlassCard.cpp app/framework/FloatingLayout.cpp app/framework/TestDriver.cpp tools/ui-scripts/chat-width.mitcad-ui tools/ui-scripts/chat-width-restart.mitcad-ui
# The Floating Chat card's width (mitcad#3197, GitHub mitcad/Mitcad#947) in
# the build VM, as tools/ui-chat-width-test.sh on Linux: the shared steps
# tools/ui-scripts/chat-width.mitcad-ui drag the card's left edge, left to
# widen it and right to narrow it, down to its least width and, in a narrow
# window, up to two thirds of the view; then
# tools/ui-scripts/chat-width-restart.mitcad-ui after a restart: the width
# comes back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-chat-width-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-chat-width'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'

# One of the shared scripts, the app started in the Floating layout, with
# the settings the runs share.
function Run-Script([string]$Name) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', '--chrome=floating')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "chat width driver timed out ($Name)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "chat width driver failed ($Name, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the Chat card's left edge ($Name)"
  Ui-StopApp
}

Run-Script 'chat-width'
Ui-ExpectLog 'Chat card width 440 remembered' 'dragged left, the Chat card widens'
Ui-ExpectLog 'Chat card width 380 remembered' 'dragged right, the Chat card narrows'
Ui-ExpectLog 'Chat card width 280 remembered' 'the Chat card stops at its least width'
$remembered = ([regex]::Matches("$(Ui-LogText)", 'Chat card width ([0-9]+) remembered') | Select-Object -Last 1).Groups[1].Value
Run-Script 'chat-width-restart'
Ui-ExpectLog "Chat card width $remembered (remembered)" 'the Chat card width comes back after a restart'
Write-Host 'PASS: the Chat card widens and narrows by its left edge and keeps the width dragged'
