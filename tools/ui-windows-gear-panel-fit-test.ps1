# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp app/commands/GearCommands.cpp app/commands/PlaceInputs.cpp app/MainWindow.cpp app/framework/FloatingLayout.cpp app/framework/TestDriver.cpp tools/ui-scripts/gear-panel-fit.mitcad-ui
# The Gear panel's controls whole and reachable (mitcad#2990, GitHub
# mitcad/Mitcad#993) in the build VM, as tools/ui-gear-panel-fit-test.sh on
# Linux: the shared steps tools/ui-scripts/gear-panel-fit.mitcad-ui in a new
# design, Floating and Docked in English, then Floating in Spanish: each of
# Gear's fourteen types picked by its icon, the last, Spur, placed on the XY
# plane with two reference distances, then in a 1024 x 520 window Profile
# Shift scrolled into view and typed and OK clicked under the scrolled
# inputs. No Gear panel's input is ever logged clipped; Profile Shift lies within the
# page's view, and in the Floating card the page scrolls.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-gear-panel-fit-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-gear-panel-fit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/gear-panel-fit.mitcad-ui'

$runs = @(
  @{ Name = 'Floating'; Layout = 'floating'; Args = @() },
  @{ Name = 'Docked'; Layout = 'docked'; Args = @() },
  @{ Name = 'Floating, Spanish'; Layout = 'floating'; Args = @('--language=es') })
$index = 0
foreach ($run in $runs) {
  $name = $run.Name
  $layout = $run.Layout
  Write-Host "=== $name"
  $index++
  # A fresh profile for each run.
  Set-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @('[shortcuts]')
  Ui-StartApp "gear-panel-fit-$index" (@('--ui=qt', '--no-mcp', "--chrome=$layout") + $run.Args)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${name}: the Gear panel driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: the Gear panel driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Added gear (Spur), 20 teeth, module 2' "${name}: OK under the scrolled inputs adds the gear"
  Ui-ExpectLog 'TestDriver: done' "${name}: every type icon clicked, the form scrolled"
  if ($run.Args -contains '--language=es') {
    Ui-ExpectLog 'Command Engranaje started' "${name}: the panel in Spanish"
  }
  $all = @(Ui-LogLines)
  # No label, field, selection button or icon of the Gear panel cut, at any
  # time.
  $clipped = @($all | Where-Object { $_ -match '^Panel \S+ inputs clipped: ' } | Sort-Object -Unique)
  if ($clipped.Count -gt 0) {
    $clipped | ForEach-Object { Write-Host "     $_" }
    Ui-Fail "${name}: an input of the Gear panel is clipped"
  }
  if (@($all | Where-Object { $_ -match '^Panel \S+ inputs: none clipped$' }).Count -eq 0) {
    Ui-Fail "${name}: the Gear panel's inputs were never checked"
  }
  Write-Host "ok   ${name}: no input of the Gear panel clipped"
  # The low window: from the last type picked (Spur) to the gear added.
  $from = -1
  $to = -1
  for ($i = 0; $i -lt $all.Count; $i++) {
    if ($all[$i] -match '^(Gear|Engranaje): (Type|Tipo) = ') { $from = $i }
    if ($all[$i] -match 'Added gear \(Spur\)') { $to = $i; break }
  }
  if ($from -lt 0 -or $to -lt $from) { Ui-Fail "${name}: no type picked before the gear was added" }
  $lines = $all[$from..$to]
  $view = $lines | Where-Object { $_ -match '^Panel \S+ view y -?[0-9]+ to -?[0-9]+, ' } | Select-Object -Last 1
  if (-not ($view -and $view -match '^Panel \S+ view y (-?[0-9]+) to (-?[0-9]+), scrolled -?[0-9]+ of ([0-9]+)')) {
    Ui-Fail "${name}: the page's view was not logged in the low window"
  }
  $top = [int]$Matches[1]
  $bottom = [int]$Matches[2]
  $range = [int]$Matches[3]
  Write-Host "     $view"
  $place = $lines | Where-Object { $_ -match '^Panel \S+ input profile_shift at -?[0-9]+,-?[0-9]+$' } | Select-Object -Last 1
  if (-not ($place -and $place -match ' at -?[0-9]+,(-?[0-9]+)$')) {
    Ui-Fail "${name}: Profile Shift's place was not logged in the low window"
  }
  $y = [int]$Matches[1]
  if ($y -lt $top -or $y -gt $bottom) {
    Ui-Fail "${name}: Profile Shift at y $y, outside the page's view (y $top to $bottom)"
  }
  Write-Host "ok   ${name}: Profile Shift at y $y, within the page's view (y $top to $bottom)"
  if ($layout -eq 'floating') {
    if ($range -le 0) {
      Ui-Fail "${name}: the Floating page did not scroll in the 1024 x 520 window (the form is no longer higher than its card)"
    }
    Write-Host "ok   ${name}: the Floating page scrolls ($range px)"
  }
  Ui-StopApp
}
Write-Host 'PASS: the Gear panel''s controls whole and reachable, Floating and Docked'
