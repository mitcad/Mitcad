# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/commands/EmbossCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli
# Each kind of open sketch curve in the commands that take sketch curves
# (mitcad#2730) in the build VM, as
# tools/ui-curve-commands-curve-types-test.sh on Linux: the shared steps
# tools/ui-scripts/curve-commands-curve-types.mitcad-ui on the design that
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
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/curve-commands-curve-types.mitcad-ui'
Ui-StartApp 'curve-commands-curve-types' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(1200000)) { Ui-Fail 'curve commands curve types driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "curve commands curve types driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Sweep Path: 1 sketch curve \[sketch curve c5 of F5\]' 'Sweep takes the offset curve as its path'
Ui-ExpectLog 'TestDriver: done' 'each kind of curve is taken in each command and previews'
Ui-StopApp
Write-Host 'PASS: each kind of sketch curve in the commands that take sketch curves'
