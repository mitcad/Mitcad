# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CurveOnFaceInsert.cpp app/framework/CommandSessionHover.cpp core/model/src/features/curve_on_face.rs app/framework/TestDriver.cpp tools/cli tools/ui-scripts/curve-on-face-component-edit.mitcad-ui tools/ui-scripts/curve-on-face-component-edit.json
# Curve on Face on a face of its own component, edited again (mitcad#4559)
# in the build VM, as tools/ui-curve-on-face-component-edit-test.sh on
# Linux: the shared steps tools/ui-scripts/curve-on-face-component-edit.mitcad-ui
# on a placed, active component's block with a five-point curve on its top,
# both ends held Tangent, that mitcad-cli makes
# (tools/ui-scripts/curve-on-face-component-edit.json). Inner points
# dragged in reopened edits and kept.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-curve-on-face-component-edit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-curve-on-face-component-edit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'curve-on-face-component-edit.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-component-edit.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-component-edit.mitcad-ui'
Ui-StartApp 'curve-on-face-component-edit' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'curve-on-face-component-edit driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "curve-on-face-component-edit driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Curve on Face: loaded 5 points, start tangent, end tangent' 'the edit reopened with the five points and both held ends'
Ui-ExpectLog 'Curve on Face: point 3 dragged to ' 'an inner point was dragged in the reopened edit'
Ui-ExpectLog 'Curve on Face: point 2 dragged to ' 'another inner point was dragged after reopening again'
Ui-ExpectLog 'Curve on Face: point 4 dragged to ' 'the third inner point was dragged after reopening again'
Ui-ExpectLog 'Edited F5' 'the dragged points were kept with OK'
Ui-ExpectLog 'TestDriver: done' "Curve on Face reopened on its own component's face (mitcad#4559): every step of the script"
Ui-StopApp
Write-Host "PASS: Curve on Face reopened on its own component's face (mitcad#4559)"
