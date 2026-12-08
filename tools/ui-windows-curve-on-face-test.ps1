# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/curve_on_face.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/curve-on-face.mitcad-ui tools/ui-scripts/curve-on-face.json
# Curve on Face (mitcad#3532) in the build VM, as
# tools/ui-curve-on-face-test.sh on Linux: the shared steps
# tools/ui-scripts/curve-on-face.mitcad-ui on the block that mitcad-cli
# makes (tools/ui-scripts/curve-on-face.json). Fit points clicked on its
# top, one taken out and another added, the curve added and reopened.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-curve-on-face-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-curve-on-face'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'curve-on-face.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/curve-on-face.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/curve-on-face.mitcad-ui'
Ui-StartApp 'curve-on-face' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'curve-on-face driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "curve-on-face driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Curve on Face: point 2 taken out, 2 left' 'a click on a point took it out'
Ui-ExpectLog 'Added curve on face through 3 points' 'the curve was added through its three points'
Ui-ExpectLog 'TestDriver: done' 'Curve on Face (mitcad#3532): every step of the script'
Ui-StopApp
Write-Host 'PASS: Curve on Face (mitcad#3532)'
