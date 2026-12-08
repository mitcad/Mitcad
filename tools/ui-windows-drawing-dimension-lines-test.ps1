# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/annotations.rs core/model-api/src/drawing_annotations.rs core/model-drawing/src
# check-all sources: tools/ui-scripts/drawing-dimension-lines.mitcad-ui tools/ui-scripts/drawing-dimension-lines.json
# A drawing dimension's own texts on lines of their own (mitcad#3664) in
# the build VM, as tools/ui-drawing-dimension-lines-test.sh on Linux: the
# shared steps tools/ui-scripts/drawing-dimension-lines.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drawing-dimension-lines.json):
# Dimension on a .5 in hole of an ASME inch drawing; 2x in Text Before;
# Enter and THRU ALL in Text After put THRU ALL on a line of its own; undo,
# redo; a Replace Value of two lines, then cleared.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-dimension-lines-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-dimension-lines'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'holed.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-dimension-lines.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-dimension-lines.mitcad-ui'
Ui-StartApp 'drawing-dimension-lines' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'dimension lines driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "dimension lines driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"type":"dimension"' 'the dimension asked for'
Ui-ExpectLog 'TestDriver: done' 'the texts typed on lines of their own, undone, redone and replaced'
Ui-StopApp
Write-Host 'PASS: drawing dimension lines'
