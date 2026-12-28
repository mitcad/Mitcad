# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SweepCommands.cpp app/commands/SketchCurvePicks.cpp
# check-all sources: app/commands/CommandSupport.cpp core/model/src/features/curve_loop/spatial_loops.rs tools/cli
# The closed flat loops of a 3D sketch out of its sketch plane as profiles
# (mitcad#7383) in the build VM, as tools/ui-spatial-loop-profiles-test.sh on
# Linux: the shared steps tools/ui-scripts/spatial-loop-profiles.mitcad-ui on
# the design mitcad-cli makes (tools/ui-scripts/spatial-loop-profiles.json),
# Floating and Docked. A loop that leans up in front of a 2D sketch's:
# hovered and clicked inside, extruded, edited to thin walls, revolved,
# swept, and lofted from a second loop of the same sketch.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-spatial-loop-profiles-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-spatial-loop-profiles'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/spatial-loop-profiles.mitcad-ui'

foreach ($layout in @('floating', 'docked')) {
  $design = Join-Path $work "spatial-loop-profiles-$layout.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/spatial-loop-profiles.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design was not made ($layout)" }
  Ui-StartApp "spatial-loop-profiles-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail "loop profiles driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "loop profiles driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'Added extrude (New Body)' "$layout`: the loop extruded"
  Ui-ExpectLog 'Added loft (New Body) through 2 sections' "$layout`: two loops of one sketch lofted"
  Ui-ExpectLog 'TestDriver: done' "$layout`: the hover, the picks, the solids, the edits and the cancel ran"
  Ui-StopApp
}
Write-Host 'PASS: closed flat loops of a 3D sketch as profiles'
