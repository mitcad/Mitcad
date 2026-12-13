# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CurveOnFaceInsert.cpp core/model/src/features/curve_on_face.rs app/framework/TestDriver.cpp tools/cli tools/ui-scripts/curve-on-face-linked.mitcad-ui tools/ui-scripts/curve-on-face-linked.json
# Curve on Face on another component's face, held at another component's
# curve (mitcad#4183) in the build VM, as tools/ui-curve-on-face-linked-test.sh
# on Linux: the shared steps tools/ui-scripts/curve-on-face-linked.mitcad-ui
# on a placed component's block with a curve on its top that mitcad-cli
# makes (tools/ui-scripts/curve-on-face-linked.json). A point inserted on
# the curve between two, the start held Tangent to the component's curve,
# the curve added and reopened.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-curve-on-face-linked-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-curve-on-face-linked'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'curve-on-face-linked.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-linked.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/curve-on-face-linked.mitcad-ui'
Ui-StartApp 'curve-on-face-linked' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'curve-on-face-linked driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "curve-on-face-linked driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Curve on Face: point 2 inserted at ' "a click on the curve on the other component's face inserted a point between two"
Ui-ExpectLog 'Added curve on face through 3 points, start tangent' "the curve was added with its start held at the other component's curve"
Ui-ExpectLog 'Curve on Face: loaded 3 points, start tangent, end free' 'the edit reopened with them'
Ui-ExpectLog 'Edited F4' "a point dragged in the reopened edit on the other component's face was kept (mitcad#4559)"
Ui-ExpectLog 'TestDriver: done' 'Curve on Face across components (mitcad#4183): every step of the script'
Ui-StopApp
Write-Host 'PASS: Curve on Face across components (mitcad#4183)'
