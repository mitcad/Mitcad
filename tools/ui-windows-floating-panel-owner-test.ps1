# SPDX-License-Identifier: MIT
# check-all sources: app/framework/FloatingPanelWindow.cpp app/framework/FloatingPanelWindow.hpp
# check-all sources: app/framework/TestDriverDocks.cpp app/framework/DockState.cpp app/MainWindowDocks.cpp
# check-all sources: tools/ui-scripts/floating-panel-owner-float.mitcad-ui
# check-all sources: tools/ui-scripts/floating-panel-owner-restored.mitcad-ui
# The floated panels without task bar buttons of their own (mitcad#4368,
# after mitcad#4326; GitHub mitcad/Mitcad#1488) on Windows, the shared input
# scripts tools/ui-scripts/floating-panel-owner-*.mitcad-ui as
# tools/ui-floating-panel-owner-test.sh runs them on Linux:
#   1. float: nothing kept; the Browser floated with its Float button, the
#      Command panel floated at a place, the Timeline floated, hidden from
#      View > Panels and shown again; kept when MitCad ends.
#   2. restored: the next start restores the three floating.
# After each, the test driver's expect-dock-owned reads each panel's native
# window: its owner (GetWindow GW_OWNER) is the main window's, it has no
# WS_EX_APPWINDOW (an owned window without it has no task bar button), and
# it is still a normal window with a title bar, sizing borders and a
# maximize box, no tool window (mitcad#3259). The scripts wait for a file
# that the Linux runner makes after its xprop reading; here nothing reads
# the windows from outside, so the files are made before the start.
# Docked (--chrome=docked).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-floating-panel-owner-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-floating-panel-owner'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$env:MITCAD_TEST_STEP_MS = '100'
$read = Join-Path $script:UiOut 'panel-owner-read'
New-Item -ItemType Directory -Force $read | Out-Null
foreach ($stage in @('float', 'restored')) {
  Set-Content -Encoding ascii (Join-Path $read $stage) 'read by the test driver only'
}
$env:MITCAD_PANEL_OWNER_READ = $read

# Run-Owner name script: one Docked start of MitCad running
# tools/ui-scripts/floating-panel-owner-<script>.mitcad-ui; the app ends
# with it.
function Run-Owner([string]$Name, [string]$Script) {
  Write-Host "--- $Name"
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/floating-panel-owner-$Script.mitcad-ui"
  Ui-StartApp "floating-panel-owner-$Script" @('--ui=qt', '--no-mcp', '--chrome=docked')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "$($Name): the floating panel driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($Name): the floating panel driver failed (exit code $exitCode)"
  }
  foreach ($dock in @('browserDock', 'commandDock', 'timelineDock')) {
    Ui-ExpectLog "TestDriver: dock $dock owned by the main window: " "$($Name): $dock owned by the main window, no task bar button"
  }
  Ui-ExpectLog 'TestDriver: done' $Name
  Ui-LogLines | Where-Object { $_ -match '^(TestDriver: dock [a-zA-Z]+ owned |Floating panel |Dock state)' } |
    ForEach-Object { Write-Host "     $_" }
}

Run-Owner '1. floated: the Float button, a place, shown again from View > Panels' 'float'
Ui-ExpectLog 'Dock state saved: ' '1. the docks kept when MitCad ends'
$lines = @(Get-Content $ini)
foreach ($dock in @('browserDock', 'commandDock', 'timelineDock')) {
  if (-not ($lines -match "^floating.$dock.screen=")) { Ui-Fail "1. the floating $dock is not kept" }
}
Write-Host 'ok   1. the three floating panels kept'
Ui-StopApp

Run-Owner '2. restored floating at the next start' 'restored'
Ui-StopApp
Write-Host 'PASS: the floated panels are owned by the main window, no task bar buttons of their own'
