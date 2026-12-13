# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-point-preview.mitcad-ui tools/ui-scripts/sketch-point-preview.json
# The sketch Point tool shows the point a click would place under the
# pointer before the click (mitcad#4539) in the build VM, as
# tools/ui-sketch-point-preview-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-point-preview.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sketch-point-preview.json). The tool's
# preview is logged from the pointer's moves, so the checks hold also
# where the view never paints (session 0).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-point-preview-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-point-preview'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'point-preview.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-point-preview.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-point-preview.mitcad-ui'
Ui-StartApp 'sketch-point-preview' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'sketch point preview driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch point preview driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Point preview at (-10, -10)' 'the preview point follows the pointer over empty sketch plane'
Ui-ExpectLog 'Point preview at (10, -10)' 'and moves with it'
Ui-ExpectLog 'at (-20, 10)' 'the click places the point where the preview showed it'
Ui-ExpectLog 'TestDriver: done' 'the preview, the click and the end of the tool ran'
Ui-StopApp
Write-Host 'PASS: sketch Point tool preview under the pointer'
