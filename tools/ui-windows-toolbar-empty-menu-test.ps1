# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/MainWindow.cpp app/framework/TestDriverPointer.cpp tools/ui-scripts/toolbar-empty-menu.mitcad-ui
# A right-click on an empty part of the toolbar panel (mitcad#5007) in the
# build VM, as tools/ui-toolbar-empty-menu-test.sh on Linux: the shared
# steps tools/ui-scripts/toolbar-empty-menu.mitcad-ui in the Floating and
# the Docked layout. The tab row's free room and an empty spot of the page
# open the tabs' menu of the tab shown, in the Docked layout followed by the
# window's panels; a tab's right-click keeps the tabs' menu alone.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-toolbar-empty-menu-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-toolbar-empty-menu'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/toolbar-empty-menu.mitcad-ui'

# The shared script in one layout.
function Run-Layout([string]$Layout) {
  Ui-StartApp "toolbar-empty-menu-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "toolbar empty-part menu driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "toolbar empty-part menu driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the toolbar panel's empty parts ($Layout)"
  Ui-ExpectLog 'Ribbon empty part right-clicked at ' "a right-click on an empty part of the toolbar panel ($Layout)"
  $menus = @(Ui-LogLines | Where-Object { $_ -match '^Ribbon panel menu SOLID: ' })
  $panels = @($menus | Where-Object { $_ -match 'Reset Toolbar \| - \| Browser \| Timeline( \| |$)' }).Count
  $alone = @($menus | Where-Object { $_ -match 'Reset Toolbar$' }).Count
  if ($Layout -eq 'docked') {
    if ($panels -ne 2 -or $alone -ne 0) {
      $menus | ForEach-Object { Write-Host "     $_" }
      Ui-Fail "docked: the tabs' menu of the empty parts lacks the window's panels"
    }
  } elseif ($alone -ne 2 -or $panels -ne 0) {
    $menus | ForEach-Object { Write-Host "     $_" }
    Ui-Fail "floating: the tabs' menu of the empty parts is not the tabs' entries alone"
  }
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: the tabs menu from the toolbar panel''s empty parts, with the panels in the Docked layout'
