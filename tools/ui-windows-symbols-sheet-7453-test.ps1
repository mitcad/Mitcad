# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/drawings/DrawingWorkspaceSymbols.cpp app/drawings/DrawingWorkspaceDraft.cpp
# check-all sources: app/drawings/DrawingWorkspaceSheetSelect.cpp app/drawings/DrawingWorkspaceSelect.cpp
# check-all sources: app/drawings/DrawingWorkspaceLayers.cpp app/drawings/DrawingSheetView.cpp app/drawings/DrawingSheetView.hpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DraftSnap.cpp app/drawings/DraftSelection.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/drafting/src/snap core/drafting/src/snap.rs core/drafting/src/command/symbol_cmd.rs
# check-all sources: core/model-api/src/drafting_snap.rs core/model-api/src/drafting.rs core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/symbols-sheet-7453.mitcad-ui tools/ui-scripts/symbols-sheet-7453.json
# Symbols on a drawing's sheet (mitcad#7453) in the build VM, as
# tools/ui-symbols-sheet-7453-test.sh on Linux: the shared steps
# tools/ui-scripts/symbols-sheet-7453.mitcad-ui on the design mitcad-cli
# makes, in the Floating layout: Add Symbol's points on the sheet's grid and
# on a view's edges, ended by Esc, a right click and Enter on the sheet; a
# placed symbol hovered, selected, dragged onto the grid, turned in
# Properties and deleted.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-symbols-sheet-7453-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-symbols-sheet-7453'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $work 'library'
$design = Join-Path $work 'drawing.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/symbols-sheet-7453.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The folder with forward slashes.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/symbols-sheet-7453.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '60'
Ui-StartApp 'symbols-sheet-7453' @('--ui=qt', '--no-mcp', '--no-recovery', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(90000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing Esc: ends symbol' 'Esc on the sheet ended Add Symbol'
Ui-ExpectLog '"undo":"Move in the paper space of Sheet1 of Drawing1"' 'a placed symbol dragged on the sheet'
Ui-ExpectLog 'TestDriver: done' 'every step passed'
Ui-StopApp
Write-Host "PASS: symbols on a drawing's sheet"
