# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/DisabledButtonMenu.hpp app/framework/TestDriverPointer.cpp tools/ui-scripts/toolbar-disabled-button.mitcad-ui
# A disabled toolbar button's right-click menu (mitcad#6386) in the build
# VM, as tools/ui-toolbar-disabled-button-test.sh on Linux: the shared steps
# tools/ui-scripts/toolbar-disabled-button.mitcad-ui in the Floating and the
# Docked layout of an empty design. Revolve's own button, a pinned Sweep and
# the Pattern split button open the menu an enabled button has.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-toolbar-disabled-button-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-toolbar-disabled-button'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/toolbar-disabled-button.mitcad-ui'

# The shared script in one layout.
function Run-Layout([string]$Layout) {
  Ui-StartApp "toolbar-disabled-button-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "disabled toolbar button driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "disabled toolbar button driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "a disabled toolbar button's menu ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: a disabled toolbar button opens its right-click menu in both layouts'
