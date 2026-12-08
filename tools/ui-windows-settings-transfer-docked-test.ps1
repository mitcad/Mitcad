# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowDocks.cpp app/framework/DockLayoutTransfer.cpp app/framework/DockLayoutTransfer.hpp
# check-all sources: app/framework/SettingsTransfer.cpp app/framework/SettingsTransfer.hpp app/view/PreferencesTransfer.cpp
# check-all sources: app/framework/DockState.cpp app/framework/DockState.hpp app/WindowManager.cpp app/MainWindow.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp app/framework/AppSettings.cpp
# check-all sources: app/framework/CommandLayout.cpp app/framework/Ribbon.cpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverDocks.cpp
# check-all sources: tools/ui-scripts/settings-transfer-docked-export.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-import.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-restart.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-floating.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-older.mitcad-ui
# check-all sources: tools/ui-scripts/settings-transfer-docked-older-check.mitcad-ui
# Export and Import Settings with the Docked layout's panels, the whole
# cycle through starts of MitCad (mitcad#3436, follow-up of mitcad#3258) on
# Windows, the shared input scripts
# tools/ui-scripts/settings-transfer-docked-*.mitcad-ui as
# tools/ui-settings-transfer-docked-test.sh runs them on Linux:
#   1. export (the source profile, Docked): the Browser and the Command
#      panel at the right (the Browser above), the Timeline closed, the
#      Projects panel shown, Revolve's toolbar button removed; Export
#      Settings with the default groups. A copy without the panels and the
#      Projects choice stands for a file of an older version.
#   2. import (a fresh destination profile, Docked): Import Settings of the
#      file; the panels marked for the next start and not kept over at quit.
#   3. restart: the imported arrangement, the Projects panel and the
#      toolbar as in the source; the arrangement kept at quit is the
#      file's, panel by panel.
#   4. floating: the Projects panel shown in the Floating layout too.
#   5. older: the destination's own change, then Import Settings of the
#      older file: nothing marked, the Projects choice kept.
#   6. older-check: the next start restores this computer's arrangement.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-settings-transfer-docked-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-settings-transfer-docked'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$settingsFile = Join-Path $work 'docked.mitcad-settings'
$olderFile = Join-Path $work 'older.mitcad-settings'
foreach ($stale in @($settingsFile, $olderFile)) {
  if (Test-Path $stale) { Remove-Item -Force $stale }
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# Run-Transfer name script chrome: one start of MitCad in the layout
# running tools/ui-scripts/settings-transfer-docked-<script>.mitcad-ui; the
# app ends with it.
$script:Runs = 0
function Run-Transfer([string]$Name, [string]$Script, [string]$Chrome) {
  Write-Host "--- $Name"
  $script:Runs++
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/settings-transfer-docked-$Script.mitcad-ui"
  Ui-StartApp ("settings-transfer-docked-$($script:Runs)-$Script") @('--ui=qt', '--no-mcp', "--chrome=$Chrome")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "$($Name): the settings transfer driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($Name): the settings transfer driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' $Name
  Ui-LogLines | Where-Object { $_ -match '^(Dock state|Dock layout|Projects panel at the start)' } |
    ForEach-Object { Write-Host "     $_" }
}

# Ini-Value path section key: the value of key in [section] of an INI file
# ('' when it has none).
function Ini-Value([string]$Path, [string]$Section, [string]$Key) {
  $inside = $false
  foreach ($line in @(Get-Content $Path)) {
    if ($line -match '^\[') { $inside = ($line -eq "[$Section]"); continue }
    if ($inside -and $line.StartsWith("$Key=")) { return $line.Substring($Key.Length + 1) }
  }
  return ''
}

# Dock-Layout path: the Docked panels' arrangement an INI file holds
# (dockLayout/<panel>/area, position, shown): a line "panel <name> <side>
# <shown>" for each panel and "place <side> <rank> <name>" for each shown
# one, ranked in its side's order; one text.
function Dock-Layout([string]$Path) {
  $values = @{}
  $docks = [ordered]@{}
  $inside = $false
  foreach ($line in @(Get-Content $Path)) {
    if ($line -match '^\[') { $inside = ($line -eq '[dockLayout]'); continue }
    if (-not $inside) { continue }
    $match = [regex]::Match($line, '^([^\\=]+)\\([^=]+)=(.*)$')
    if (-not $match.Success) { continue }
    $dock = $match.Groups[1].Value
    $values["$dock/$($match.Groups[2].Value)"] = $match.Groups[3].Value
    $docks[$dock] = $true
  }
  $panels = @()
  $places = @()
  foreach ($dock in $docks.Keys) {
    $area = $values["$dock/area"]
    $shown = $values["$dock/shown"]
    $panels += "panel $dock $area $shown"
    if ($shown -eq 'true') {
      $places += [pscustomobject]@{ Area = $area; Position = [int]$values["$dock/position"]; Name = $dock }
    }
  }
  $lines = @($panels | Sort-Object)
  $rank = @{}
  foreach ($place in @($places | Sort-Object Area, Position)) {
    if (-not $rank.ContainsKey($place.Area)) { $rank[$place.Area] = 0 }
    $lines += "place $($place.Area) $($rank[$place.Area]) $($place.Name)"
    $rank[$place.Area]++
  }
  return ($lines -join "`n")
}

Run-Transfer '1. source: panels moved, closed and shown, a toolbar button removed, exported' 'export' 'docked'
if (-not (Test-Path $settingsFile)) { Ui-Fail '1. the settings file was not written' }
$sourceLayout = Dock-Layout $settingsFile
$sourceLayout -split "`n" | ForEach-Object { Write-Host "     file: $_" }
$sourceLines = @($sourceLayout -split "`n")
foreach ($expected in @('panel browserDock right true', 'panel timelineDock bottom false', 'panel projectsDock left true',
                        'place right 0 browserDock', 'place right 1 commandDock')) {
  if (-not ($sourceLines -contains $expected)) { Ui-Fail "1. the file's panels lack '$expected'" }
}
if ((Ini-Value $settingsFile 'projects' 'panelTopBar') -ne 'true') { Ui-Fail "1. the file does not carry the Projects panel's choice" }
if ((Ini-Value $settingsFile 'view' 'timelineHidden') -ne 'true') { Ui-Fail "1. the file does not carry the Timeline's choice (hidden)" }
$text = [System.IO.File]::ReadAllText($settingsFile)
if (-not $text.Contains('solid.revolve')) { Ui-Fail '1. the file does not carry the toolbar customization' }
if ($text -match '(?m)^\[dockState\]') { Ui-Fail '1. the file carries the kept Qt arrangement (dockState)' }
Write-Host 'ok   1. the file carries the panels by side, place and visibility, the Projects choice and the toolbar'
Ui-StopApp

# A file of an older version: no Docked panels, no Projects choice of the
# top bar's layouts, no Timeline choice (mitcad#3663); the layout group
# still listed.
$section = ''
$olderLines = foreach ($line in @(Get-Content $settingsFile)) {
  if ($line -match '^\[') { $section = $line }
  if ($section -eq '[dockLayout]') { continue }
  if ($section -eq '[projects]' -and $line -match '^panelTopBar=') { continue }
  if ($section -eq '[view]' -and $line -match '^timelineHidden=') { continue }
  $line
}
[System.IO.File]::WriteAllText($olderFile, (($olderLines -join "`n") + "`n"))
$olderText = [System.IO.File]::ReadAllText($olderFile)
if ($olderText -notmatch '(?m)^groups=.*layout') { Ui-Fail 'the older file does not list the layout group' }
if ($olderText -match '(?m)^(\[dockLayout\]|panelTopBar=|timelineHidden=)') { Ui-Fail 'the older file still has the new entries' }

# A fresh profile for the destination.
$script:UiSettings = Join-Path $script:UiOut 'settings-destination'
Remove-Item -Recurse -Force $script:UiSettings -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $script:UiSettings 'Mitcad') | Out-Null
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
Set-Content -Encoding ascii $ini @('[shortcuts]')

Run-Transfer '2. destination: a fresh profile imports the file' 'import' 'docked'
Ui-ExpectLog 'Dock state not saved: the imported arrangement waits for the next start' `
  "2. the window's arrangement not kept over the imported one"
Ui-StopApp
if ((Ini-Value $ini 'dockState' 'imported') -ne 'true') { Ui-Fail '2. the import did not mark the arrangement for the next start' }
if ((Ini-Value $ini 'projects' 'panelTopBar') -ne 'true') { Ui-Fail '2. the Projects choice was not imported' }

Run-Transfer '3. restart: the imported arrangement' 'restart' 'docked'
Ui-ExpectLog 'Dock state saved: ' '3. the arrangement kept when MitCad ends'
Ui-StopApp
if (Ini-Value $ini 'dockState' 'imported') { Ui-Fail '3. the imported mark is still set after the restart' }
$destLayout = Dock-Layout $ini
if ($destLayout -ne $sourceLayout) {
  Write-Host '     file:'
  $sourceLayout -split "`n" | ForEach-Object { Write-Host "       $_" }
  Write-Host '     destination:'
  $destLayout -split "`n" | ForEach-Object { Write-Host "       $_" }
  Ui-Fail "3. the destination's panels differ from the source's"
}
Write-Host "ok   3. the destination's panels match the source's: sides, order and visibility"

Run-Transfer "4. Floating: the Projects panel's choice of both layouts" 'floating' 'floating'
Ui-StopApp

Run-Transfer "5. the destination's own change, then an older file imported" 'older' 'docked'
Ui-ExpectLog 'Dock state saved: ' "5. the window's arrangement kept when MitCad ends"
if (@(Ui-LogLines) -match '^Dock state not saved') { Ui-Fail '5. the older file marked an arrangement for the next start' }
Ui-StopApp
if (Ini-Value $ini 'dockState' 'imported') { Ui-Fail '5. the older file marked an arrangement for the next start' }
if ((Ini-Value $ini 'projects' 'panelTopBar') -ne 'true') { Ui-Fail '5. the older file took the Projects choice back to its default' }
Write-Host 'ok   5. nothing marked, the Projects choice kept'

Run-Transfer "6. the destination's arrangement and Projects choice as they were" 'older-check' 'docked'
Ui-StopApp
Write-Host 'PASS: Docked settings transfer'
