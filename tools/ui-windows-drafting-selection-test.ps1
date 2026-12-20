# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/model-api/src/drafting_line.rs core/drafting/src/select core/drafting/src/select.rs core/drafting/src/grips core/drafting/src/grips.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-selection.mitcad-ui tools/ui-scripts/drafting-selection.json
# 2D drafting selection and grips (mitcad#4739) in the build VM: the steps
# tools/ui-scripts/drafting-selection.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-selection.json: Drawing1 with
# three lines in its model space): in the Model tab's drawing area a
# window selects the lines wholly inside it, a crossing the line it
# touches in their place, and a press on that line's end grip with 5
# typed stretches the end 5 towards the pointer.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-selection-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-selection'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-selection.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-selection.mitcad-ui'
Ui-StartApp 'drafting-selection' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting selection driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting selection driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting selection: 2 selected by window, window found 2' 'the window selected the lines inside it'
Ui-ExpectLog 'Drafting selection: 1 selected by window, crossing found 1' 'the crossing selected the line it touches'
Ui-ExpectLog 'Drafting grip edit at 60,40 (end)' 'the end grip started Grip Edit'
Ui-ExpectLog 'Grip Edit in the model space of Drawing1' 'the typed distance stretched the end'
Ui-ExpectLog 'TestDriver: done' 'the drawing area selected and stretched'
Ui-StopApp
Write-Host 'PASS: drafting selection'
