# SPDX-License-Identifier: MIT
# check-all sources: app/saw/SawTools.cpp app/saw/ConvertSolidsDialog.cpp app/saw/SawPlanDialog.cpp app/saw/SawSavingsDialog.cpp app/drawings/SawPlanPanel.cpp app/MainWindowMake.cpp core/model/src/document/sheet_parts.rs core/model-api/src/plates.rs core/model-api/src/cut_sheets/saw.rs core/model-drawing/src/straight_cuts.rs core/model-drawing/src/saw_pages.rs app/framework/TestDriver.cpp tools/cli tools/ui-scripts/saw-plan.mitcad-ui tools/ui-scripts/saw-plan.json
# Saw plans (app/command-notes/saw-plan.md) in the build VM, as
# tools/ui-saw-plan-test.sh on Linux: the shared steps
# tools/ui-scripts/saw-plan.mitcad-ui on the design that mitcad-cli makes.
# The plates among a design's solids are made sheet parts, laid out for
# straight cuts, laid out again after a change, their savings searched and
# the pages written as a PDF.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-saw-plan-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-saw-plan'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'saw-plan.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/saw-plan.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/saw-plan.mitcad-ui'
Ui-StartApp 'saw-plan' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'saw-plan driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "saw-plan driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Converted solids to sheet parts: 2, 0 failed' 'the plates were converted'
Ui-ExpectLog 'Saw plan savings: 810: 1, 811: 1, 812: 2' 'the savings were searched'
Ui-ExpectLog 'TestDriver: done' 'Saw plans: every step of the script'
Ui-StopApp
Write-Host 'PASS: Saw plans'
