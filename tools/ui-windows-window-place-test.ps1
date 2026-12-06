# SPDX-License-Identifier: MIT
# check-all sources: app/framework/WindowPlace.cpp app/framework/WindowPlace.hpp app/WindowManager.cpp
# check-all sources: app/DocumentFrame.cpp app/main.cpp app/framework/FitToScreen.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverWindowFit.cpp
# check-all sources: tools/ui-scripts/window-place-save.mitcad-ui tools/ui-scripts/window-place-restore.mitcad-ui
# check-all sources: tools/ui-scripts/window-place-maximized.mitcad-ui tools/ui-scripts/window-place-on-screen.mitcad-ui
# check-all sources: tools/ui-scripts/window-place-full-screen-save.mitcad-ui tools/ui-scripts/window-place-full-screen.mitcad-ui
# check-all sources: tools/ui-scripts/window-place-full-screen-cover.mitcad-ui app/MainWindowFullScreen.cpp app/platform/windows/WindowsFrame.cpp
# check-all sources: tools/ui-scripts/window-place-maximized-cover.mitcad-ui
# The design window's size, place and state kept between starts
# (mitcad#1710, GitHub mitcad/Mitcad#283) on Windows, the shared input
# scripts tools/ui-scripts/window-place-*.mitcad-ui as
# tools/ui-window-place-test.sh runs them on Linux:
#   1. Nothing kept: the start size; the window resized to 900 x 600 and
#      moved to 70, 50; kept when MitCad ends.
#   2. Started again: the same size and place (its frame included);
#      maximized, kept so.
#   3. Windows only (mitcad#3503): started again maximized, covering its
#      screen's available area exactly (the state given before the
#      window's first show), in both layouts, and kept maximized with its
#      normal place. Started again: maximized; made normal, the same size
#      and place; a new window at that size, cascaded.
#   4. A kept place on a monitor no longer connected, one half off the
#      screen with its title bar above the top, and one larger than the
#      screen (written into the settings): the whole window within the
#      primary screen's available area.
#   5. Windows only (mitcad#3392): made full screen and kept so; started
#      again in full screen, covering its screen exactly (the state given
#      before the window's first show), and made normal at its place;
#      full screen over a maximized window kept and covering the screen at
#      the next start, in the Docked layout too and at a display scale of
#      150 %.
#   6. Windows only (mitcad#3503): a kept maximized state (written into the
#      settings) started maximized, covering the screen's available area,
#      at a display scale of 150 %.
# In the Floating layout; 1 and 2 also in the Docked one.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-window-place-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-window-place'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$env:MITCAD_TEST_STEP_MS = '100'

# Run-Place name script layout: one start of MitCad running
# tools/ui-scripts/window-place-<script>.mitcad-ui; the app ends with it.
$script:Runs = 0
function Run-Place([string]$Name, [string]$Script, [string]$Layout) {
  Write-Host "--- $Name"
  $script:Runs++
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/window-place-$Script.mitcad-ui"
  Ui-StartApp ("window-place-$($script:Runs)-$Script-$Layout") @('--ui=qt', '--no-mcp', "--chrome=$Layout")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "$($Name): the window place driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($Name): the window place driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' $Name
  Ui-LogLines | Where-Object { $_ -match '^(Window place|TestDriver: window )' } | ForEach-Object { Write-Host "     $_" }
  Ui-StopApp
}

# Expect-Kept line description: the settings file has the line.
function Expect-Kept([string]$Line, [string]$Description) {
  $lines = @(Get-Content $ini)
  if ($lines -notcontains $Line) { Ui-Fail "$($Description): '$Line' not in the settings ($($lines -join ' '))" }
  Write-Host "ok   $Description"
}

# Seed-Place geometry description: a kept place written into the settings,
# on no connected screen's area as a whole; MitCad moves it onto the
# primary one.
function Seed-Place([string]$Geometry, [string]$Description) {
  Set-Content -Encoding ascii $ini @('[mainWindow]', "geometry=@Rect($Geometry)", 'screen=gone-monitor', 'maximized=false')
  Run-Place $Description 'on-screen' 'floating'
}

foreach ($layout in @('floating', 'docked')) {
  Set-Content -Encoding ascii $ini @('[shortcuts]')
  Run-Place "$($layout): nothing kept, resized and moved" 'save' $layout
  Ui-ExpectLog 'Window place saved: ' "$($layout): the place kept when MitCad ends"
  Expect-Kept 'maximized=false' "$($layout): kept as a normal window"
  Run-Place "$($layout): started again at the same size and place" 'restore' $layout
  Expect-Kept 'maximized=true' "$($layout): kept as maximized"
}

# 3. A kept maximized state (mitcad#3503): started again maximized, covering
# the screen's available area exactly, in both layouts; kept maximized with
# its normal place, which the next start finds again when made normal.
Run-Place 'docked: started again maximized, covering the available area' 'maximized-cover' 'docked'
Expect-Kept 'maximized=true' 'docked: kept as maximized again'
Run-Place 'floating: started again maximized, covering the available area' 'maximized-cover' 'floating'
Expect-Kept 'maximized=true' 'floating: kept as maximized again'
Run-Place 'floating: started again maximized, normal at the same place' 'maximized' 'floating'

Seed-Place '3000 200 900 600' 'a removed monitor: on the primary screen'
Seed-Place '-450 -20 900 600' 'half off the screen, the title bar above the top: on the screen'
Seed-Place '-100 -100 4000 3000' 'larger than the screen: within it'

# 5. A kept full screen (mitcad#3392): MitCad started again opens in full
# screen covering its screen exactly, and made normal it is back at its
# place; full screen over a maximized window (F11), kept, covers the
# screen at the next start in both layouts, and on the session's small
# screen at a display scale of 150 % (QT_SCALE_FACTOR).
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Run-Place 'floating: made full screen, kept so' 'full-screen-save' 'floating'
Expect-Kept 'fullScreen=true' 'floating: kept as full screen'
Run-Place 'floating: started again in full screen, covering the screen; normal at the same place' 'full-screen' 'floating'
Expect-Kept 'fullScreen=true' 'floating: kept as full screen over a maximized window'
Run-Place 'docked: started in full screen, covering the screen' 'full-screen-cover' 'docked'
$env:QT_SCALE_FACTOR = '1.5'
Run-Place 'floating at 150 %: started in full screen, covering the screen' 'full-screen-cover' 'floating'
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue

# 6. A kept maximized state at a display scale of 150 % (mitcad#3503): the
# place written into the settings fits the session's small screen at that
# scale; started maximized, covering the screen's available area.
Set-Content -Encoding ascii $ini @('[mainWindow]', 'geometry=@Rect(60 50 600 400)', 'maximized=true', 'fullScreen=false')
$env:QT_SCALE_FACTOR = '1.5'
Run-Place 'floating at 150 %: started maximized, covering the available area' 'maximized-cover' 'floating'
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Write-Host 'PASS: window place'
