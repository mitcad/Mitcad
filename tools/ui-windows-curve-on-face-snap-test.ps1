# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSessionHover.cpp core/model/src/features/curve_on_face.rs core/model/src/document/datums.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/curve-on-face-snap.mitcad-ui tools/ui-scripts/curve-on-face-snap.json
# Curve on Face's held ends marked where the model holds them, and its
# first or last point snapped onto a curve's end (mitcad#4413) in the build
# VM, as tools/ui-curve-on-face-snap-test.sh on Linux: the shared steps
# tools/ui-scripts/curve-on-face-snap.mitcad-ui on the block with two curves
# on its top that mitcad-cli makes (tools/ui-scripts/curve-on-face-snap.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-curve-on-face-snap-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-curve-on-face-snap'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'curve-on-face-snap.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-snap.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-snap.mitcad-ui'
Ui-StartApp 'curve-on-face-snap' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'curve-on-face-snap driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "curve-on-face-snap driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Curve on Face Start Target: 1 ' 'the start was held at the other curve'
Ui-ExpectLog 'Curve on Face: point 3 snapped onto ' 'the last point snapped onto the other curve'
Ui-ExpectLog 'Added curve on face through 3 points, end tangent' 'the curve was added with its snapped end held Tangent'
Ui-ExpectLog 'TestDriver: done' 'Curve on Face held ends and snapped ends (mitcad#4413): every step of the script'
Ui-StopApp
Write-Host 'PASS: Curve on Face held ends and snapped ends (mitcad#4413)'
