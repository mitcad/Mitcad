# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/model-api/src/simulation_transient.rs core/fea
# check-all sources: tools/ui-scripts/simulate-thermal-over-time.mitcad-ui tools/ui-scripts/simulate-thermal-over-time.json
# Thermal studies over time in the Simulate workspace (mitcad#6152) in the
# build VM, as tools/ui-simulate-thermal-over-time-test.sh on Linux: the
# shared steps tools/ui-scripts/simulate-thermal-over-time.mitcad-ui in the
# Floating and the Docked layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-thermal-over-time.json):
# a study set over time in Thermal Settings, a heater on for ten minutes from
# a CSV file, solved; Results at a time, the time to reach a temperature and
# the animation over time; the probes' curves; a thermal stress study at ten
# minutes.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-thermal-over-time-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-thermal-over-time'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-thermal-over-time.mitcad-ui'
Set-Content -Path (Join-Path $work 'heater.csv') -Value @('Time (min),Factor', '0,1', '10,1', '10,0') -Encoding Ascii
Set-Content -Path (Join-Path $work 'notes.csv') -Value @('Heater on at noon', 'Off after ten minutes') -Encoding Ascii
$made = Join-Path $work 'simulate-thermal-over-time.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-thermal-over-time.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-thermal-over-time-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-thermal-over-time-$chrome" @('--ui=qt', '--no-mcp', '--no-native-dialogs', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the thermal driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the thermal driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation thermal condition Heater1 over time: 0 1; 600 1; 600 0' "${chrome}: the heater's times read from the file"
  Ui-ExpectLog 'Simulation time animation: Thermal1 shown to its end' "${chrome}: the temperatures animated to the end"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: a study over time set up, solved and shown at a time, over time and as curves"
  Ui-StopApp
}
Write-Host 'PASS: Simulate thermal studies over time'
