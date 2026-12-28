# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model-api/src/simulation.rs core/model-api/src/simulation_drop.rs
# check-all sources: core/fea/src/impact tools/ui-scripts/simulate-drop.mitcad-ui tools/ui-scripts/simulate-drop.json
# Drop studies in the app (mitcad#7011) in the build VM, as
# tools/ui-simulate-drop-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-drop.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-drop.json):
# a drop study made by a script and edited from its row in the Browser keeps
# its settings; a plastic case dropped from a meter on its corner is set up on
# the Drop Test tab, its solve's time told, canceled twice and solved, its results
# read in Drop Test Results and its motion played, in metric and in inches; a knock.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-drop-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-drop'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# Empty at the start, as the Linux test's own folder: a report an earlier
# run saved there would make Save Report ask whether to replace it.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-drop.mitcad-ui'
$made = Join-Path $work 'simulate-drop.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-drop.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-drop-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-drop-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(400000)) { Ui-Fail "${chrome}: the drop driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the drop driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: a script's drop study keeps its settings; a case dropped on its corner is set up, solved, read and played"
  Ui-ExpectLog 'Drop estimate of DropTest1: Solving takes about ' "${chrome}: the solve's time is told before the solve"
  Ui-ExpectLog 'Drop solved: DropTest1: The highest stress is ' "${chrome}: the solve ends with its verdict in words"
  Ui-StopApp
}
Write-Host 'PASS: drop studies'
