# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ThicknessAnalysis.cpp app/commands/InspectCommands.cpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp tools/ui-scripts/thickness-analysis.mitcad-ui
# Thickness Analysis (mitcad#2639) in the build VM, as
# tools/ui-thickness-analysis-test.sh on Linux: the shared steps
# tools/ui-scripts/thickness-analysis.mitcad-ui on the plate with a boss
# mitcad-cli makes in the work folder (tools/ui-scripts/thickness-analysis.json).
# Inspect > Thickness Analysis colors the faces from the thinnest wall, 2 mm,
# to the thickest, 40 mm; its own limits of 2.5 and 4 mm mark the walls under
# and over them; OK keeps it as Thickness1, which is hidden, shown, edited,
# saved (checked in the file here), deleted and undone.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-thickness-analysis-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-thickness-analysis'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'thickness-analysis-part.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/thickness-analysis.json') --save $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the plate with a boss was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/thickness-analysis.mitcad-ui'
Ui-StartApp 'thickness-analysis' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'thickness analysis driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "thickness analysis driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Inspect Thickness Analysis: thinnest 2.000 mm on Body1, thickest 40.000 mm on Body1' 'the thinnest and the thickest wall'
Ui-ExpectLog 'over 4 mm: ' 'the walls over a maximum of 4 mm'
Ui-ExpectLog 'Kept Thickness Analysis as Thickness1' 'kept in the document'
Ui-ExpectLog 'Deleted analysis Thickness1' 'deleted from its context menu'
Ui-ExpectLog 'TestDriver: done' 'Thickness Analysis through the UI'
$saved = Get-Content -Raw $design
if (-not $saved.Contains('"type": "thickness"') -or -not $saved.Contains('"name": "Thickness1"')) {
  Ui-Fail 'no Thickness1 thickness analysis in the saved file'
}
Write-Host 'ok   the analysis is in the saved file'
Ui-StopApp
Write-Host 'PASS: Thickness Analysis is computed, kept, saved and deleted'
