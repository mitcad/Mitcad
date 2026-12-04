# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowFullScreen.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/framework/CommandRegistry.hpp app/framework/Command.hpp
# check-all sources: app/resources/layout/default.json app/framework/TestDriverDocumentWindows.cpp
# check-all sources: tools/ui-scripts/full-screen.mitcad-ui tools/ui-scripts/full-screen-custom-key.mitcad-ui
# check-all sources: app/platform/WindowsFrame.hpp app/platform/windows/WindowsFrame.cpp
# View > Full Screen (mitcad#3100, GitHub mitcad/Mitcad#937) on Windows, in
# the Floating and the Docked layout, each with two starts running the shared
# input scripts as tools/ui-full-screen-test.sh runs them on Linux:
#   1. full-screen, a fresh profile: F11 and View > Full Screen enter and
#      leave full screen from a normal window (back at its place and size)
#      and from a maximized one (maximized again, as the system has it:
#      session 0 does not maximize the window, which comes back normal
#      there; capture-window-state); the check mark follows a
#      full screen set on the window itself; a command's panel stays usable
#      through the change.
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
$script:Runs = 0
function Run-Full([string]$Layout, [string]$Script, [string]$Name) {
  Write-Host "--- $Name"
  $script:Runs++
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/full-screen$Script.mitcad-ui"
  Ui-StartApp ("full-screen-$($script:Runs)-$Layout") @('--ui=qt', '--no-mcp', "--chrome=$Layout")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "$($Name): the full screen driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($Name): the full screen driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' $Name
  Ui-LogLines | Where-Object { $_ -match '^Full screen ' } | ForEach-Object { Write-Host "     $_" }
  Ui-StopApp
}

foreach ($layout in @('floating', 'docked')) {
  Set-Content -Encoding ascii $ini @('[shortcuts]')
  Run-Full $layout '' "$($layout): F11 and View > Full Screen from a normal and a maximized window"
  Set-Content -Encoding ascii $ini @('[shortcuts]', 'view.toolbar_panel=F11')
  Run-Full $layout '-custom-key' "$($layout): F11 kept as the user's Toolbar Panel key"
}
Write-Host 'PASS: full screen entered and left'
