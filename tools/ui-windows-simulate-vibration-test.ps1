# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation_fatigue.rs core/model-api/src/simulation_fatigue.rs
# check-all sources: core/model-api/src/simulation_vibration.rs core/fea/src/modal
# check-all sources: tools/ui-scripts/simulate-vibration.mitcad-ui tools/ui-scripts/simulate-vibration.json
# The Simulate workspace's vibration studies (mitcad#6852) in the build
# VM, as tools/ui-simulate-vibration-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-vibration.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-vibration.json: the Vibration tab, a
# study made and set up in the panels (material, Fixed, Shaking, Frequencies
# and Damping, mesh), Check, Solve, Vibration Results with the largest
# stress, the peaks named by mode, a picked point's curves and the shape
# played with its phase, a fatigue study of its stress, and the supports
# shaken at random.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-vibration-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-vibration'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-vibration.mitcad-ui'
$made = Join-Path $work 'simulate-vibration.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-vibration.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-vibration-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-vibration-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the vibration driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the vibration driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation study type of Vibration1: vibration' "${chrome}: a vibration study made"
  # (Fixed text, not a pattern; the driver's own trace of its patterns has no such line.)
  Ui-ExpectLog ' Hz, a natural frequency (mode 1): ' "${chrome}: the arm's first mode"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the panels, the largest stress, the curves named by mode, the played shape, its fatigue and a random shaking"
  Ui-StopApp
}
Write-Host 'PASS: Simulate vibration studies'
