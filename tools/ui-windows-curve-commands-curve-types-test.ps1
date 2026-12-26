# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/commands/EmbossCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli
# Each kind of open sketch curve in the commands that take sketch curves
# (mitcad#2730) in the build VM, as
# tools/ui-curve-commands-curve-types-test.sh and its two parts on Linux:
# the shared steps tools/ui-scripts/curve-commands-curve-types.mitcad-ui,
# curve-commands-curve-paths.mitcad-ui and
# curve-commands-curve-surfaces.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/curve-commands-curve-types.json): a
# spline, an elliptical arc, a conic, an equation curve and an offset curve
# in Rib, Web, Sweep, Pipe, Surface Extrude, Surface Revolve and Surface
# Sweep (each previews) and in Emboss (which says why it takes none).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-curve-commands-curve-types-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-curve-commands-curve-types'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'curve-commands.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/curve-commands-curve-types.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
# The shared steps are three scripts since mitcad#5993 split them for the
# Linux tests' time (Rib, Web and Emboss; Sweep's and Pipe's paths; the
# surface commands): each runs in an app of its own, in turn.
$parts = @(
  @{ Name = 'curve-commands-curve-types'; Check = 'Rib Curves: 1 sketch curve [sketch curve c9 of F4]'; What = 'Rib takes the equation curve' },
  @{ Name = 'curve-commands-curve-paths'; Check = 'Sweep Path: 1 sketch curve [sketch curve c5 of F5]'; What = 'Sweep takes the offset curve as its path' },
  @{ Name = 'curve-commands-curve-surfaces'; Check = 'Surface Sweep Profiles: 1 sketch curve [sketch curve c9 of F4]'; What = 'Surface Sweep takes the equation curve' })
foreach ($part in $parts) {
  $name = $part.Name
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(1200000)) { Ui-Fail "$name driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$name driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog $part.Check $part.What
  Ui-ExpectLog 'TestDriver: done' "${name}: each kind of curve is taken in each command and previews"
}
Ui-StopApp
Write-Host 'PASS: each kind of sketch curve in the commands that take sketch curves'
