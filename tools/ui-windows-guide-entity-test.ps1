# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials/GuideStep.cpp app/tutorials/TutorialGuide.cpp app/tutorials/MainWindowGuide.cpp app/MainWindow.hpp tools/ui-scripts/guide-entity.mitcad-ui
# A tutorial's guide step on an exact entity of the design (mitcad#3254) on
# Windows, as tools/ui-guide-entity-test.sh does on Linux: the shared steps
# tools/ui-scripts/guide-entity.mitcad-ui in an empty design (a kind-only
# step done by any side of a rectangle; a curve the sketch does not have
# reported missing; the rectangle's right side outlined, its other sides
# mismatches, the outline following a zoom and turns, and a click at its
# middle completing the step).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-guide-entity-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-guide-entity'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/guide-entity.mitcad-ui'
Ui-StartApp 'guide-entity' @('--ui=qt', '--no-mcp')
# The handle read while the app runs: without it ExitCode stays empty
# after the exit (Start-Process -PassThru).
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'Guide entity driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Guide entity driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Guide: step any done: a sketch_curve picked' 'a kind-only step is done by any side, as before'
Ui-ExpectLog 'Guide: step gone target missing: sketch curve c999 of ' 'a curve the sketch does not have is reported missing'
Ui-ExpectLog 'Guide: step right pick sketch curve ' 'another side of the same kind is a mismatch'
Ui-ExpectLog 'Guide: step right done: sketch curve ' 'the right side picked at its outline after a zoom and turns completes it'
Ui-ExpectLog 'TestDriver: done' 'guide entity steps completed'
Ui-StopApp
Write-Host 'PASS: Guide steps on an exact entity'
