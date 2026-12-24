# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/NoteRow.cpp app/framework/NoteTable.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ListLineLayout.cpp app/resources/layout/default.json
# check-all sources: core/fea core/model/src/simulation core/model/src/document/simulation.rs core/model/src/document/simulation_mesh.rs
# check-all sources: core/model/src/document/simulation_directions.rs core/model-api/src/simulation_mesh.rs core/model-api/src/simulation_reactions.rs
# check-all sources: tools/ui-scripts/simulate-loads.mitcad-ui tools/ui-scripts/simulate-loads.json
# Load cases, forces by geometry, reactions and the mesh before the solve in
# the Simulate workspace (mitcad#6149) in the build VM, as
# tools/ui-simulate-loads-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-loads.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-loads.json): a force into a slanted face, a
# rotation, two load cases with factors, the mesh estimate, the mesh made and
# shown before the solve, each case's reactions beside its loads, and a
# contact's conductance.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-loads-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-loads'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-loads.mitcad-ui'
$made = Join-Path $work 'simulate-loads.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-loads.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-loads-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-loads-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the loads driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the loads driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation mesh panel: Bar, meshed' "${chrome}: the mesh shown before the solve"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: a force into a slanted face, a rotation, two load cases, the mesh before the solve, the reactions and a conductance"
  Ui-StopApp
}
Write-Host 'PASS: Simulate loads'
