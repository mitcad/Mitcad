# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/model-api/src/drafting_line.rs core/drafting/src/select core/drafting/src/select.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-keys-6791.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Delete and Ctrl+Z in 2D drafting (mitcad#6791, cloud report 2473) in the
# build VM, in the reporter's Floating layout: the steps
# tools/ui-scripts/drafting-keys-6791.mitcad-ui on a drawing with an empty
# model space: on the Model tab a line drawn, clicked, erased by Delete and
# brought back by Ctrl+Z, with the focus on the drawing area and in the
# command line's empty field; the typed text's own keys; the keys while a
# command runs, in Sketch Mode and on a sheet.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-keys-6791-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-keys-6791'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-mode.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-keys-6791.mitcad-ui'
Ui-IconsOnly
Ui-StartApp 'drafting-keys-6791' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting keys driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting keys driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting Delete: 1 selected' 'Delete took the selected line'
Ui-ExpectLog 'Undo: Erase in the model space of Drawing1' 'Ctrl+Z brought the line back on the Model tab'
Ui-ExpectLog 'Drafting command ended by Undo or Redo: line' 'Ctrl+Z ended the running Line'
Ui-ExpectLog 'Undo: Erase in the paper space of Sheet1 of Drawing1' 'Ctrl+Z brought the line of the sheet back'
Ui-ExpectLog 'TestDriver: done' 'the keys erased, undid and edited the typed text'
Ui-StopApp
Write-Host 'PASS: drafting keys'
