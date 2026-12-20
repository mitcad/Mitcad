# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PrimitiveCommands.cpp app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/primitive.rs geometry/src/primitive.cpp
# check-all sources: tools/ui-scripts/primitive-tube.mitcad-ui
# Tube (mitcad#5761) on Mesa's software renderer, as
# tools/ui-primitive-tube-test.sh does on Linux: the shared steps
# tools/ui-scripts/primitive-tube.mitcad-ui in an empty design (a tube from
# the Create group on XY, edited; volumes, faces and the refusal of a bad
# Inner Diameter checked).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-primitive-tube-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-primitive-tube'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_VOLUMES = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/primitive-tube.mitcad-ui'
Ui-StartApp 'primitive-tube' @('--ui=qt', '--no-mcp')
# The handle read while the app runs: without it ExitCode stays empty
# after the exit (Start-Process -PassThru).
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'primitive tube driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "primitive tube driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a tube from the Create group placed on XY and edited, its volumes, faces and refusal'
Ui-StopApp
Write-Host 'PASS: primitive tube'
