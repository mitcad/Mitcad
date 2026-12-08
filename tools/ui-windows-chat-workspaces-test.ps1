# SPDX-License-Identifier: MIT
# check-all sources: app/agent/MainWindowChat.cpp app/drawings/MainWindowDrawings.cpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/MainWindowRender.cpp app/MainWindowDocks.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/chat-workspaces-floating.mitcad-ui tools/ui-scripts/chat-workspaces-docked.mitcad-ui tools/ui-scripts/chat-workspaces.json
# Chat in the Drawing and Render workspaces (mitcad#3645, GitHub
# mitcad/Mitcad#1239) in the build VM, as tools/ui-chat-workspaces-test.sh
# on Linux: the shared steps tools/ui-scripts/chat-workspaces-floating.mitcad-ui
# and chat-workspaces-docked.mitcad-ui on the design that mitcad-cli makes
# (tools/ui-scripts/chat-workspaces.json: a block and a drawing). The top
# bar's Chat, Ctrl+Shift+L, the Chat dock's close button and View > Panels >
# Chat show and hide the one Chat card or dock in a drawing and in Render,
# its check agreeing with what shows; the last choice holds across Design,
# Drawing and Render; the drawing's column and Render's Settings card stand
# left of the Floating card; Restore Default Layout during Render keeps it.
# Cycles renders on the CPU.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-chat-workspaces-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-chat-workspaces'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @('[render]', 'device=cpu')
$env:MITCAD_RENDER_SAMPLES = '4'
$env:MITCAD_TEST_STEP_MS = '100'
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'chat-workspaces.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/chat-workspaces.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work

# The layout's script on the design.
function Run-Layout([string]$Layout) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/chat-workspaces-$Layout.mitcad-ui"
  Ui-StartApp "chat-workspaces-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail "chat workspaces driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "chat workspaces driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "Chat in Drawing and Render ($Layout)"
}

Run-Layout 'floating'
# Render's Settings card left of the Chat card in the wide window.
$pairs = 0
foreach ($line in ((Ui-LogText) -split "`r?`n")) {
  $settings = [regex]::Match($line, '^Floating cards: window 1280x.*renderSettingsPanel (-?\d+),-?\d+ (\d+)x\d+')
  $chat = [regex]::Match($line, '; chatCard (-?\d+),')
  if (-not $settings.Success -or -not $chat.Success) { continue }
  $pairs++
  $right = [int]$settings.Groups[1].Value + [int]$settings.Groups[2].Value
  if ($right -gt [int]$chat.Groups[1].Value) {
    Ui-Fail "the Render Settings card reaches under the Chat card (its right end $right, the Chat card at $($chat.Groups[1].Value))"
  }
}
if ($pairs -eq 0) { Ui-Fail 'no Floating cards line with both the Render Settings card and the Chat card' }
Write-Host "ok   the Render Settings card stands left of the Chat card ($pairs layouts)"
Ui-StopApp
Run-Layout 'docked'
Ui-ExpectLog 'Dock state: the default arrangement restored: ' 'Restore Default Layout during Render (docked)'
Ui-StopApp
Write-Host 'PASS: Chat in Drawing and Render'
