# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlightView.cpp app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/aero core/airfoil core/flight core/ffi/src/flight.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_aerodynamics.rs
# check-all sources: tools/ui-scripts/simulate-aerodynamics.mitcad-ui tools/ui-scripts/simulate-aerodynamics.json
# Aircraft studies and Test Flight in the Simulate workspace (mitcad#6073,
# mitcad#6077) in the build VM, as tools/ui-simulate-aerodynamics-test.sh on
# Linux: the shared steps tools/ui-scripts/simulate-aerodynamics.mitcad-ui in
# the Floating and the Docked layout on the glider that mitcad-cli makes
# (tools/ui-scripts/simulate-aerodynamics.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-aerodynamics-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-aerodynamics'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
Set-Content -Path (Join-Path $work 'height.txt') -Value '30 m' -NoNewline -Encoding ascii
$env:MITCAD_TEST_STEP_MS = '60'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-aerodynamics.mitcad-ui'
$design = Join-Path $work 'simulate-aerodynamics.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-aerodynamics.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  # A copy each, so that nothing kept of the first is offered to the second.
  $own = Join-Path $work "simulate-aerodynamics-$chrome.mitcad"
  Copy-Item -LiteralPath $design -Destination $own -Force
  Ui-StartApp "simulate-aerodynamics-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $own)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(48000)) { Ui-Fail "${chrome}: the aerodynamics driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the aerodynamics driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation solved Aircraft1: ' "${chrome}: the aerodynamics study solved"
  Ui-ExpectLog 'Test flight ended: Aircraft1 (closed)' "${chrome}: a test flight flown and closed"
  # A regular expression (a decimal point or comma, a no-break space before
  # the unit), which Ui-ExpectLog does not take; the driver has ended.
  if ("$(Ui-LogText)" -match '(?m)^TestDriver: captured flight_height_label = Height 3[.,]0\u00A0m [(]testFlightHeightNow[.]text[)]\r?$') {
    Write-Host "ok   ${chrome}: the test flight height label shows 3 m"
  } else {
    Ui-Fail "${chrome}: the test flight height label does not show 3 m"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the aircraft read, solved and shown at the sliders' flight, a flight mode, and a test flight"
  if ($chrome -eq 'floating') {
    $collapsed = Get-Content -LiteralPath $script:UiLog | Where-Object { $_ -match '^Ribbon collapsed SIMULATE_AERODYNAMICS: ' } | Select-Object -Last 1
    if ($collapsed -ne 'Ribbon collapsed SIMULATE_AERODYNAMICS: none') {
      Ui-Fail "${chrome}: the Aircraft tab does not fit 1024 px ('$collapsed')"
    }
    Write-Host "ok   ${chrome}: the Aircraft tab fits 1024 px"
  }
  Ui-StopApp
}
Write-Host 'PASS: Simulate aerodynamics studies and Test Flight'
