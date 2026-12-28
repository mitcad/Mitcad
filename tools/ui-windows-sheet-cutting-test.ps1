# SPDX-License-Identifier: MIT
# check-all sources: app/framework/LengthField.cpp app/framework/SheetStockFields.cpp app/drawings/NestFlatPatternsDialog.cpp app/drawings/CutSheetCutting.cpp app/drawings/DrawingWorkspace.cpp app/cam/NestPartsDialog.cpp app/cam/MainWindowCamNest.cpp core/model-api/src/cut_sheets/kerf.rs core/model-api/src/cut_sheets/packing.rs core/model-api/src/cut_sheets/nest.rs core/model-drawing/src/nesting.rs app/framework/TestDriver.cpp tools/cli tools/ui-scripts/sheet-cutting.mitcad-ui tools/ui-scripts/sheet-cutting.json
# The windows of sheet cutting (mitcad#7222) in the build VM, as
# tools/ui-sheet-cutting-test.sh on Linux: the shared steps
# tools/ui-scripts/sheet-cutting.mitcad-ui on the design that mitcad-cli makes
# (tools/ui-scripts/sheet-cutting.json), in the Floating and then the Docked
# layout: Nest Flat Patterns, the cut sheet's panel and Nest Parts, in
# millimetres and in inches.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sheet-cutting-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sheet-cutting'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sheet-cutting.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  $design = Join-Path $work "sheet-cutting-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sheet-cutting.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  Ui-StartApp "sheet-cutting-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "the sheet-cutting script timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the sheet-cutting script failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "every step of the script ($chrome)"
}
Ui-StopApp
Write-Host 'PASS: sheet cutting (mitcad#7222)'
