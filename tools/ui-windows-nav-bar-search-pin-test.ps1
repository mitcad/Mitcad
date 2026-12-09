# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp app/MainWindow.cpp app/view/NavigationBar.cpp app/framework/NavigationBarPins.cpp tools/ui-scripts/nav-bar-search-pin.mitcad-ui tools/ui-scripts/nav-bar-search-pin-restart.mitcad-ui tools/ui-scripts/turntable.json
# Turntable pinned to the navigation bar from the command search
# (mitcad#3858, GitHub mitcad/Mitcad#1298) in the build VM, as
# tools/ui-nav-bar-search-pin-test.sh on Linux: in the Floating and then
# the Docked layout, each from saved pins that leave Turntable out
# (navigationBarPins "inspect.measure, solid.parameters"), the shared steps
# tools/ui-scripts/nav-bar-search-pin.mitcad-ui pin it from the search
# result's menu and run it from the bar and the View menu; restarted,
# tools/ui-scripts/nav-bar-search-pin-restart.mitcad-ui finds the three pins,
# runs the button and unpins Turntable from the search again, the other
# pins kept.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-nav-bar-search-pin-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-nav-bar-search-pin'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'turntable.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/turntable.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The settings' INI file of the test's own (Ui-Init).
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'

# The saved pins set to $value, under the INI file's [General] group.
function Set-Pins([string]$value) {
  $lines = @(Get-Content $ini | Where-Object { -not $_.StartsWith('navigationBarPins=') })
  $result = @()
  $done = $false
  foreach ($line in $lines) {
    $result += $line
    if (-not $done -and $line -eq '[General]') {
      $result += "navigationBarPins=$value"
      $done = $true
    }
  }
  if (-not $done) { $result = @('[General]', "navigationBarPins=$value") + $result }
  Set-Content -Encoding ascii $ini $result
}

# The saved pins are $expected (ids joined by commas, without spaces).
function Expect-Pins([string]$expected, [string]$what) {
  $line = @(Get-Content $ini | Where-Object { $_.StartsWith('navigationBarPins=') }) | Select-Object -Last 1
  $value = if ($line) { ($line.Substring('navigationBarPins='.Length) -replace '[" ]', '') } else { '<none>' }
  if ($value -ne $expected) { Ui-Fail "${what}: navigationBarPins is '$value', not '$expected'" }
  Write-Host "ok   ${what}: navigationBarPins '$expected'"
}

# The app on a copy of the design with the shared steps of $steps.
function Run-Script([string]$chrome, [string]$steps, [string]$what) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$steps"
  $run = Join-Path $work "run-$chrome.mitcad"
  Copy-Item -Force $design $run
  Ui-StartApp "nav-bar-search-pin-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $run)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${chrome}: the driver timed out ($what)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the driver failed ($what, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: ${what}: every step of the script"
}

foreach ($chrome in @('floating', 'docked')) {
  Write-Host "=== Turntable pinned from the command search ($chrome)"
  # Saved pins that leave Turntable out, each round from the same start.
  Set-Pins 'inspect.measure, solid.parameters'
  Run-Script $chrome 'nav-bar-search-pin.mitcad-ui' 'pinned from the search'
  Ui-ExpectLog 'Pinned to navigation bar: Turntable' "${chrome}: Turntable pinned from the search"
  Ui-StopApp
  Expect-Pins 'inspect.measure,solid.parameters,view.turntable' "${chrome}: Turntable saved after the other pins"
  Run-Script $chrome 'nav-bar-search-pin-restart.mitcad-ui' 'restarted and unpinned from the search'
  Ui-ExpectLog 'Unpinned from navigation bar: Turntable' "${chrome}: Turntable unpinned from the search"
  Ui-StopApp
  Expect-Pins 'inspect.measure,solid.parameters' "${chrome}: the other pins kept"
}
Write-Host 'PASS: Turntable pinned from the command search (mitcad#3858)'
