# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/OcctViewer.cpp app/sketch/SketchChains.cpp app/framework/TestDriver.cpp
# check-all sources: core/model-api/src/sketch_loop.rs tools/cli
# Project's double-click on another sketch's curve (mitcad#5278) on
# Windows, the shared input script
# tools/ui-scripts/sketch-project-double-click.mitcad-ui as
# tools/ui-sketch-project-double-click-test.sh runs it on Linux: a
# rectangle side's loop into Project with Options' Geometry; in Project
# a single click one curve, a double-click a rectangle side's four sides as
# one undo step, the corner line alone and an open polyline's lines not in
# the sketch yet; a single click still takes back one pick.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-project-double-click'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'project-double-click.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-project-double-click.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch project double-click fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = (Join-Path $PSScriptRoot 'ui-scripts/sketch-project-double-click.mitcad-ui')
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'sketch-project-double-click' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(170000)) { Ui-Fail 'sketch project double-click driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch project double-click driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Project Geometry: loop c3, c6, c8, c10 of F1 applied' 'a double-click projects the rectangle'
Ui-ExpectLog 'TestDriver: done' "Project's double-click projects a curve's loop or chain"
Ui-StopApp
Write-Host 'PASS: sketch project double-click'
