# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli
# Each kind of sketch curve clicked in Extrude (mitcad#2594) in the build VM,
# as tools/ui-extrude-thin-curve-types-test.sh on Linux: the shared steps
# tools/ui-scripts/extrude-thin-curve-types.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/extrude-thin-curve-types.json): each
# open curve with Type left as Extrude and with Thin Extrude set first,
# each closed curve with Thin Extrude, and each wall previews.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-extrude-thin-curve-types-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-extrude-thin-curve-types'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'curve-types.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/extrude-thin-curve-types.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/extrude-thin-curve-types.mitcad-ui'
Ui-StartApp 'extrude-thin-curve-types' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail 'extrude thin curve types driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "extrude thin curve types driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Extrude Profiles: 2 sketch curves' 'the spline and the line joined are taken'
Ui-ExpectLog 'TestDriver: done' 'each kind of sketch curve is taken and its wall previews'
Ui-StopApp
Write-Host 'PASS: each kind of sketch curve in Thin Extrude'
