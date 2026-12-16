# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AccessibilityAnalysis.cpp app/commands/InspectCommands.cpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/framework/ResultRows.cpp app/view/PrintOverlay.cpp tools/ui-scripts/accessibility-analysis.mitcad-ui
# Accessibility Analysis (mitcad#2638) in the build VM, as
# tools/ui-accessibility-analysis-test.sh on Linux: the shared steps
# tools/ui-scripts/accessibility-analysis.mitcad-ui on the block with a
# pocket cut from its bottom that mitcad-cli makes in the work folder
# (tools/ui-scripts/accessibility-analysis.json). Inspect > Accessibility
# Analysis from +Z, from -Z, with a 5 mm tool and from the XY plane; the
# result rows paint and show their faces; OK keeps it as Accessibility1,
# computed again when the pocket's parameter changes, hidden, shown, edited,
# saved (checked in the file here), deleted and undone.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-accessibility-analysis-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-accessibility-analysis'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'pocket-block.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/accessibility-analysis.json') --save $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the block with a pocket was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/accessibility-analysis.mitcad-ui'
Ui-StartApp 'accessibility-analysis' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'accessibility analysis driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "accessibility analysis driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Inspect Accessibility Analysis: direction (0, 0, 1), tool radius 0 mm' 'from +Z by a ray'
Ui-ExpectLog 'tool radius 5 mm, 0 obstacle(s): Body1 accessible 4400.0 mm^2' 'a 5 mm tool'
Ui-ExpectLog 'Panel Accessibility Analysis result Partly accessible hovered: 5 places' 'a row paints its faces'
Ui-ExpectLog 'Accessibility Analysis: shows box:' 'a row shows its faces'
Ui-ExpectLog 'Kept Accessibility Analysis as Accessibility1' 'kept in the document'
Ui-ExpectLog 'partly 1600.0 mm^2 (22.2 %)' 'computed again after the parameter changed'
Ui-ExpectLog 'Deleted analysis Accessibility1' 'deleted from its context menu'
Ui-ExpectLog 'TestDriver: done' 'Accessibility Analysis through the UI'
$saved = Get-Content -Raw $design
if (-not $saved.Contains('"type": "accessibility"') -or -not $saved.Contains('"name": "Accessibility1"')) {
  Ui-Fail 'no Accessibility1 accessibility analysis in the saved file'
}
Write-Host 'ok   the analysis is in the saved file'
Ui-StopApp
Write-Host 'PASS: Accessibility Analysis is computed, kept, updated, saved and deleted'
