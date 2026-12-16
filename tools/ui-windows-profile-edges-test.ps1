# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli
# Body edges as the profile of Extrude and Revolve (mitcad#5020) in the
# build VM, as tools/ui-profile-edges-test.sh on Linux: the shared steps
# tools/ui-scripts/profile-edges.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/profile-edges.json): a countersink's top circle
# extruded and revolved without a sketch, two open top edges refused as a
# solid in words and made a surface with Surface Extrude.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-profile-edges-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-profile-edges'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'countersink.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/profile-edges.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/profile-edges.mitcad-ui'
Ui-StartApp 'profile-edges' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'profile edges driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "profile edges driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'distance 5, of edges' 'the cylinder of the circle edge is added'
Ui-ExpectLog 'Added revolve (New Body), full turn, of edges' 'the circle edge is revolved'
Ui-ExpectLog 'make a surface only: use Surface Extrude' 'open edges are a surface only, in words'
Ui-ExpectLog 'Added surface extrude of 2 edges' 'the surface of the open edges is added'
Ui-ExpectLog 'TestDriver: done' 'Extrude and Revolve take body edges as a profile'
Ui-StopApp
Write-Host 'PASS: Extrude and Revolve of body edges'
