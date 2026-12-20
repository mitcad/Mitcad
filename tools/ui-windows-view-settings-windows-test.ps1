# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp
# check-all sources: app/view/Navigation.hpp app/WindowManager.cpp
# check-all sources: tools/ui-scripts/view-settings-windows.mitcad-ui
# check-all sources: tools/ui-scripts/view-settings-windows-restored.mitcad-ui
# The view settings with two designs open (mitcad#4454, mitcad#4472) in the
# build VM, as tools/ui-view-settings-windows-test.sh does on Linux: two
# runs, Floating, that share their settings (the INI file of Ui-Init, kept
# between them):
#   1. tools/ui-scripts/view-settings-windows.mitcad-ui on the demo block
#      and a new design: the navigation preset CA chosen in Preferences from
#      the new design works at once in the demo block's design, and its
#      View menu's visual style and grid, saved after it, leave the saved
#      navigation as it was.
#   2. tools/ui-scripts/view-settings-windows-restored.mitcad-ui after the
#      restart: CA is read back (not the default navigation) and navigates
#      the view, with the first run's visual style and grid.
# The scripts run unchanged: the driver opens the second design, the
# Preferences dialog and its OK (Return) and Cancel (Esc) itself, and its
# navigation checks send the view application events, which session 0
# takes as Linux does (tools/ui-windows-lib.ps1). Between and after the runs
# the settings file itself is read, so that a navigation written back on
# the restart cannot hide behind the live view.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-settings-windows-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-settings-windows'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'

# The settings' INI file of the test's own (Ui-Init).
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'

# Saved-View key: the value of [view] <key> in the settings file ('' without it).
function Saved-View([string]$Key) {
  $section = ''
  $value = ''
  foreach ($line in @(Get-Content $ini)) {
    if ($line.StartsWith('[')) { $section = $line.Trim(); continue }
    if ($section -eq '[view]' -and $line.StartsWith("$Key=")) { $value = $line.Substring($Key.Length + 1).Trim() }
  }
  return $value
}

# Expect-SavedNavigation when: the settings file holds CA and its scheme.
function Expect-SavedNavigation([string]$When) {
  $preset = Saved-View 'navigationPreset'
  $scheme = Saved-View 'navigationScheme'
  if ($preset -ne 'ca' -or $scheme -ne 'middle-right-tap-zoom') {
    Ui-Fail "${When}: the settings file holds the preset '$preset', scheme '$scheme', not CA (middle-right-tap-zoom)"
  }
  Write-Host "ok   ${When}: the settings file holds the preset CA (middle-right-tap-zoom)"
}

# Run-Script name script arguments: one run of the app with the shared
# script, to its end.
function Run-Script([string]$Name, [string]$Script, [string[]]$Arguments = @()) {
  Write-Host "--- $Name"
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  Ui-StartApp "view-settings-$Name" (@('--ui=qt', '--no-mcp', '--chrome=floating') + $Arguments)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-LogLines | Where-Object { $_ -match 'TestDriver|Middle and right|Navigation controls|View settings shared' } |
      Select-Object -Last 12 | ForEach-Object { Write-Host "     $_" }
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
}

Run-Script 'windows' 'view-settings-windows.mitcad-ui' @('--demo')
Ui-ExpectLog 'Preferences: navigation preset CA' 'CA chosen in Preferences'
Ui-ExpectLog 'View settings shared with 1 other window(s)' `
  "the navigation chosen in one design's Preferences reached the other design"
Ui-ExpectLog 'Middle and right navigation: a middle drag panned, middle + right orbited, a drag after a right tap came closer going up and went away going down, no context menu' `
  'CA navigates the other design at once'
Ui-ExpectLog 'TestDriver: done' 'windows: the script ran to its end'
if ([regex]::IsMatch("$(Ui-LogText)", '(?m)^TestDriver: FAIL')) { Ui-Fail 'windows: a driver assertion failed' }
Expect-SavedNavigation 'before the restart'
Ui-StopApp

Run-Script 'restored' 'view-settings-windows-restored.mitcad-ui'
Ui-ExpectLog 'Navigation controls: preset CA restored' 'CA is chosen after the restart, not the default navigation'
Ui-ExpectLog 'TestDriver: done' 'restored: the script ran to its end'
if ([regex]::IsMatch("$(Ui-LogText)", '(?m)^TestDriver: FAIL')) { Ui-Fail 'restored: a driver assertion failed' }
Expect-SavedNavigation 'after the restart'

Ui-Finish 'UI Windows view settings of two designs'
