# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/constraint core/drafting/src/constraint.rs core/drafting/src/command core/model/src/document/drawings.rs core/model-api/src/drafting_constraints.rs
# check-all sources: tools/ui-scripts/drafting-constraints.mitcad-ui tools/ui-scripts/drafting-constraints.json app/sketch/ConstraintSymbolStrokes.hpp core/drafting/src/render core/drafting/src/render.rs core/model-api/src/drafting_view.rs
# 2D drafting constraints (mitcad#4753) in the build VM: the steps
# tools/ui-scripts/drafting-constraints.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-constraints.json: Drawing1
# with one A3 sheet, a slanted line in its paper space): Geometric
# Constraint typed by its alias levels the line clicked with Horizontal,
# Dimensional Constraint makes it 80 long as d1, each as one undo step.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-constraints-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-constraints'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-constraints.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-constraints.mitcad-ui'
Ui-StartApp 'drafting-constraints' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting constraints driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting constraints driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"command":"geometric_constraint"' 'Geometric Constraint started by its alias'
Ui-ExpectLog '"undo":"Dimensional Constraint in the paper space of Sheet1 of Drawing1"' 'the dimensional constraint made as one undo step'
Ui-ExpectLog 'Drafting sheet constraints: symbols: horizontal; dynamic: d1=80' 'the symbol and the value drawn on the sheet'
Ui-ExpectLog 'Drafting sheet constraints: symbols: hidden; dynamic: hidden' 'Constraint Bar and Dynamic Constraint Display hid them'
Ui-ExpectLog '"cmd":"drafting_edit_constraint"' 'the value edited in place'
Ui-ExpectLog '"cmd":"drafting_delete_constraints"' 'the symbol picked and deleted'
Ui-ExpectLog 'TestDriver: done' 'the sheet took the constraints'
Ui-StopApp
Write-Host 'PASS: drafting constraints'
