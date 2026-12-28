# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSessionHover.cpp core/model/src/features/curve_on_face.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/curve-on-face-edit.mitcad-ui tools/ui-scripts/curve-on-face-edit.json
# Curve on Face edited like a spline (mitcad#4145) in the build VM, as
# tools/ui-curve-on-face-edit-test.sh on Linux: the shared steps
# tools/ui-scripts/curve-on-face-edit.mitcad-ui on the block with two curves
# on its top that mitcad-cli makes (tools/ui-scripts/curve-on-face-edit.json).
# A point inserted on the curve and dragged, the start held Tangent to one
# curve, the last point snapped onto the other and held Tangent
# (mitcad#4413), the curve added and reopened, a point dragged in the
# reopened edit and kept (mitcad#4559).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-curve-on-face-edit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-curve-on-face-edit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'curve-on-face-edit.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-edit.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-edit.mitcad-ui'
Ui-StartApp 'curve-on-face-edit' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'curve-on-face-edit driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "curve-on-face-edit driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Curve on Face: point 2 inserted at ' 'a click on the curve inserted a point between two'
Ui-ExpectLog 'Curve on Face: point 2 dragged to ' 'a point was dragged along the face'
Ui-ExpectLog 'Curve on Face: point 3 snapped onto ' 'the last point snapped onto the other curve (mitcad#4413)'
Ui-ExpectLog 'Added curve on face through 3 points, start tangent, end tangent' 'the curve was added with its held ends'
Ui-ExpectLog 'Curve on Face: loaded 3 points, start tangent, end tangent' 'the edit reopened with them'
Ui-ExpectLog 'Edited F5' 'a point dragged in the reopened edit was kept (mitcad#4559)'
Ui-ExpectLog 'TestDriver: done' 'Curve on Face edited like a spline (mitcad#4145): every step of the script'
Ui-StopApp
Write-Host 'PASS: Curve on Face edited like a spline (mitcad#4145)'
