# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/offset_curve.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/offset-curve.mitcad-ui tools/ui-scripts/offset-curve.json
# Offset Curve's panel (mitcad#3701) in the build VM, as
# tools/ui-offset-curve-test.sh on Linux: the shared steps
# tools/ui-scripts/offset-curve.mitcad-ui on the cylinder that mitcad-cli
# makes (tools/ui-scripts/offset-curve.json). A circle round its side and
# the side picked, Flip both ways, a distance the side cannot hold refused
# in words, OK; reopened, flipped back, OK.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-offset-curve-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-offset-curve'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'offset-curve.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/offset-curve.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/offset-curve.mitcad-ui'
Ui-StartApp 'offset-curve' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'offset-curve driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "offset-curve driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Offset Curve: Flip = on' 'Flip took the other side'
Ui-ExpectLog 'runs off the face: the face cannot hold the curve at that distance on that side' 'a distance the face cannot hold was refused in words'
Ui-ExpectLog 'Added offset curve, 5 along the face, flipped' 'the flipped curve was added'
Ui-ExpectLog 'Edited F3' 'the reopened curve was flipped back'
Ui-ExpectLog 'TestDriver: done' 'Offset Curve (mitcad#3701): every step of the script'
Ui-StopApp
Write-Host 'PASS: Offset Curve (mitcad#3701)'
