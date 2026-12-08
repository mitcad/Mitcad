# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/ProfilePicks.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli
# Thin Extrude of body geometry (mitcad#3535) in the build VM, as
# tools/ui-extrude-thin-body-geometry-test.sh on Linux: the shared steps
# tools/ui-scripts/extrude-thin-body-geometry.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/extrude-thin-body-geometry.json): a
# top face carried into Thin Extrude and joined walls around it, then two
# edges of the other block's top with the distance arrow and the wall along
# them.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-extrude-thin-body-geometry-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-extrude-thin-body-geometry'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'blocks.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/extrude-thin-body-geometry.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/extrude-thin-body-geometry.mitcad-ui'
Ui-StartApp 'extrude-thin-body-geometry' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'extrude thin body geometry driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "extrude thin body geometry driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added thin extrude (Join), distance 2, of a face' 'the walls around the face are joined'
Ui-ExpectLog 'distance 2, along edges' 'the wall along the edges is added'
Ui-ExpectLog 'TestDriver: done' 'Thin Extrude takes a face and body edges'
Ui-StopApp
Write-Host 'PASS: Thin Extrude of a face and of body edges'
