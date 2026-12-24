# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceTypeAnalysis.cpp app/commands/InspectCommands.cpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp tools/ui-scripts/surface-type-analysis.mitcad-ui
# Surface Type Analysis (mitcad#5960) in the build VM, as
# tools/ui-surface-type-analysis-test.sh on Linux: the shared steps
# tools/ui-scripts/surface-type-analysis.mitcad-ui on the five primitives
# mitcad-cli makes in the work folder
# (tools/ui-scripts/surface-type-analysis.json). Inspect > Surface Type
# Analysis gives each body's classes and the total; OK keeps it as
# SurfaceType1, which is hidden, shown, edited, saved (checked in the file
# here), deleted and undone.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-surface-type-analysis-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-surface-type-analysis'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'surface-types.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/surface-type-analysis.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the five primitives were not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/surface-type-analysis.mitcad-ui'
Ui-StartApp 'surface-type-analysis' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'surface type analysis driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "surface type analysis driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Inspect Surface Type Analysis: Body1 planar 6 face(s) 2200.0 mm^2' 'the box: six planar faces'
Ui-ExpectLog 'total planar 10 face(s) 3192.7 mm^2' 'the total of the five bodies'
Ui-ExpectLog 'Kept Surface Type Analysis as SurfaceType1' 'kept in the document'
Ui-ExpectLog 'Deleted analysis SurfaceType1' 'deleted from its context menu'
Ui-ExpectLog 'TestDriver: done' 'Surface Type Analysis through the UI'
$saved = Get-Content -Raw $design
if (-not $saved.Contains('"type": "surface_type"') -or -not $saved.Contains('"name": "SurfaceType1"')) {
  Ui-Fail 'no SurfaceType1 surface type analysis in the saved file'
}
Write-Host 'ok   the analysis is in the saved file'
Ui-StopApp
Write-Host 'PASS: Surface Type Analysis is computed, kept, saved and deleted'
