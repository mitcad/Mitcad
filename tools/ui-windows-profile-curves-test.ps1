# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp app/commands/ProfilePicks.cpp core/model/src/features/curve_loop.rs tools/cli
# Profiles of curves of several sketches and Boundary Surface's Portions to
# Keep (mitcad#3447) in the build VM, as tools/ui-profile-curves-test.sh on
# Linux: the shared steps tools/ui-scripts/profile-curves.mitcad-ui on the
# design mitcad-cli makes (tools/ui-scripts/profile-curves.json), Floating
# and Docked. Extrude, Revolve, Sweep and Loft of a rectangle's four lines
# drawn in two sketches, each edited with its curves; Boundary Surface's
# Fill a Loop of a circle and a chord across it with the arc clicked to
# keep, changed in an edit and kept when it is opened again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-profile-curves-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-profile-curves'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/profile-curves.mitcad-ui'

foreach ($layout in @('floating', 'docked')) {
  $design = Join-Path $work "profile-curves-$layout.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/profile-curves.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design was not made ($layout)" }
  Ui-StartApp "profile-curves-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail "profile curves driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "profile curves driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'Extrude Profiles: curves of several sketches, Type set to Extrude' `
    "$layout`: a curve of a second sketch makes the curves one profile"
  Ui-ExpectLog 'Added loft (New Body) through 2 sections' "$layout`: the loft of the curves to a point"
  Ui-ExpectLog 'Boundary Surface Portions to Keep: 1 sketch curve' "$layout`: the portion to keep"
  Ui-ExpectLog 'TestDriver: done' "$layout`: the picks, the solids, the edits and the portions ran"
  Ui-StopApp
}
Write-Host 'PASS: profiles of curves of several sketches and Portions to Keep'
