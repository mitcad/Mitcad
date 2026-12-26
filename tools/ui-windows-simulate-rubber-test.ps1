# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/print/RubberProperties.cpp app/print/RubberLaw.cpp app/print/MaterialProperties.cpp
# check-all sources: app/print/MaterialsDialog.cpp app/framework/NoteChart.cpp app/framework/NoteRow.cpp
# check-all sources: core/model/src/simulation core/model-leaves/src/material_rubber.rs core/model-api/src/simulation_rubber.rs core/fea/src/rubber.rs
# check-all sources: tools/ui-scripts/simulate-rubber.mitcad-ui tools/ui-scripts/simulate-rubber.json
# Rubber in the Materials window and the Results panel (mitcad#6862) in the
# build VM, as tools/ui-simulate-rubber-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-rubber.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-rubber.json):
# a rubber's law given in the Materials window by constants, a Shore A
# hardness and a tensile test's points, with the fit drawn over them; two
# nonlinear studies solved, their Results opening on the stretch and on the
# contact pressure, with the force over the movement as a chart; and the
# same in inches.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-rubber-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-rubber'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $work 'print-library'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-rubber.mitcad-ui'
$made = Join-Path $work 'simulate-rubber.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-rubber.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-rubber-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-rubber-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the rubber driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the rubber driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: a rubber's law given, fitted and drawn, its stretch and its force over the movement, in mm and in"
  Ui-StopApp
}
Write-Host 'PASS: Rubber in Materials and Results'
