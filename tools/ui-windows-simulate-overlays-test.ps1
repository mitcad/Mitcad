# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/view/SimulationGlyphsOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: core/fea/src/surface_lines.rs core/model/src/simulation core/model-api/src/simulation_overlays.rs
# check-all sources: tools/ui-scripts/simulate-overlays.mitcad-ui tools/ui-scripts/simulate-overlays.json
# Glyphs drawn while a support's or a load's panel is open, and what is drawn
# over the results (mitcad#6728) in the build VM, as
# tools/ui-simulate-overlays-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-overlays.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/simulate-overlays.json): the symbols and arrows with
# each pick and value, Animate without a moment of the Min and Max marks,
# Color Scale, Mesh Edges, Grid and Supports and Loads, Shaded glyphs, and
# New Study's bodies.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-overlays-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-overlays'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate-overlays.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-overlays.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Return'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-overlays.mitcad-ui'
Ui-StartApp 'simulate-overlays' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail 'the overlays driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the overlays driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'glyphs as they are made, the animation without marks, and what is drawn over the results'
Ui-StopApp
Write-Host 'PASS: Simulate overlays'
