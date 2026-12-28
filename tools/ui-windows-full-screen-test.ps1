# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowFullScreen.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/framework/CommandRegistry.hpp app/framework/Command.hpp
# check-all sources: app/resources/layout/default.json app/framework/TestDriverDocumentWindows.cpp
# check-all sources: tools/ui-scripts/full-screen.mitcad-ui tools/ui-scripts/full-screen-custom-key.mitcad-ui
# check-all sources: app/platform/WindowsFrame.hpp app/platform/windows/WindowsFrame.cpp
# check-all sources: app/platform/WindowsFullScreen.hpp app/platform/windows/WindowsFullScreen.cpp app/main.cpp
# View > Full Screen (mitcad#3100, GitHub mitcad/Mitcad#937) on Windows, in
# the Floating and the Docked layout, each with two starts running the shared
# input scripts as tools/ui-full-screen-test.sh runs them on Linux:
#   1. full-screen, a fresh profile: F11 and View > Full Screen enter and
#      leave full screen from a normal window (back at its place and size)
#      and, in an interactive session, from a maximized one (maximized
#      again). Session 0, where the ctest runs, does not maximize the
#      window: the script's part 3 would play parts 1 and 2 again there and
#      is left out, which the test says. The check mark follows a
#      full screen set on the window itself; a command's panel stays usable
#      through the change; in full screen the workspace list, Command
#      Search, the Create drop-down, a sketch palette's drop-down and the
#      menu button's menu open and work (mitcad#4097, GitHub
#      mitcad/Mitcad#1394), and the window has the border in full screen
#      that shows the pop-ups over it ("Full screen pop-ups: shown over it",
#      never "may stay unseen"; the border set at the start, "Full screen
#      pop-ups: a border in full screen for every window"). The VM renders
#      with Mesa, which may show the pop-ups without the border too: their
#      being seen on a hardware driver is a manual check (app/COMMANDS.md
#      "Full Screen on Windows: pop-ups over the window").
#   2. full-screen-custom-key, F11 saved as Toolbar Panel's own key: it stays
#      the user's, nothing clashes, and View > Full Screen works without a
#      key.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-full-screen-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-full-screen'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
New-Item -ItemType Directory -Force (Split-Path $ini) | Out-Null
$env:MITCAD_TEST_STEP_MS = '100'

# Run-Full layout script name: one start of MitCad in the layout running
# tools/ui-scripts/full-screen<script>.mitcad-ui; the app ends with it.
$scripts = Join-Path $PSScriptRoot 'ui-scripts'
$maximizes = (Get-Process -Id $PID).SessionId -ne 0
if (-not $maximizes) {
  # Part 3 (from "# 3." to "# 4.") as empty lines, so that the others keep
  # their line numbers.
  $part = 0
  $steps = @(Get-Content -Encoding UTF8 (Join-Path $scripts 'full-screen.mitcad-ui') | ForEach-Object {
    if ($_ -match '^# ([0-9]+)\. ') { $part = [int]$Matches[1] }
    if ($part -eq 3) { '' } else { $_ }
  })
  if (@($steps | Where-Object { $_ -match '^window-state maximized' }).Count -ne 0 -or $part -lt 4) {
    Ui-Fail 'the maximized part of full-screen.mitcad-ui was not found'
  }
  $scripts = $script:UiOut
  [IO.File]::WriteAllLines((Join-Path $scripts 'full-screen.mitcad-ui'), [string[]]$steps)
  Copy-Item -Force (Join-Path $PSScriptRoot 'ui-scripts\full-screen-custom-key.mitcad-ui') $scripts
  Write-Host 'note: session 0 does not maximize a window: full screen from a maximized one is not checked'
}
$script:Runs = 0
function Run-Full([string]$Layout, [string]$Script, [string]$Name) {
  Write-Host "--- $Name"
  $script:Runs++
  $env:MITCAD_TEST_INPUT = Join-Path $scripts "full-screen$Script.mitcad-ui"
  Ui-StartApp ("full-screen-$($script:Runs)-$Layout") @('--ui=qt', '--no-mcp', "--chrome=$Layout")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "$($Name): the full screen driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($Name): the full screen driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' $Name
  Ui-LogLines | Where-Object { $_ -match '^Full screen ' } | ForEach-Object { Write-Host "     $_" }
  # The border in full screen that keeps the pop-ups shown over the window
  # (mitcad#4097): set at the start, and the system's window has it each
  # time it is in full screen.
  Ui-ExpectLog 'Full screen pop-ups: a border in full screen for every window' "$($Name): the border in full screen set"
  Ui-ExpectLog 'Full screen pop-ups: shown over it (the window has a border)' "$($Name): the window has its border in full screen"
  if ("$(Ui-LogText)".Contains('Full screen pop-ups: may stay unseen')) {
    Ui-Fail "$($Name): the window was in full screen without its border: the pop-ups may stay unseen"
  }
  Ui-StopApp
}

foreach ($layout in @('floating', 'docked')) {
  Set-Content -Encoding ascii $ini @('[shortcuts]')
  $from = if ($maximizes) { 'a normal and a maximized window' } else { 'a normal window' }
  Run-Full $layout '' "$($layout): F11 and View > Full Screen from $from"
  Set-Content -Encoding ascii $ini @('[shortcuts]', 'view.toolbar_panel=F11')
  Run-Full $layout '-custom-key' "$($layout): F11 kept as the user's Toolbar Panel key"
}
Write-Host 'PASS: full screen entered and left'
