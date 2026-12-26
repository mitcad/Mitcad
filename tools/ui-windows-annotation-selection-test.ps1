# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowAnnotations.cpp app/MainWindowMeasurements.cpp app/view/MeasurementDrawing.cpp app/view/MeasurementOverlay.cpp app/framework/TestDriver.cpp core/model-api/src/annotations.rs tools/cli tools/ui-scripts/annotation-selection.mitcad-ui
# Annotations selected, deleted and dragged in the view (mitcad#6677) in the
# build VM, as tools/ui-annotation-selection-test.sh on Linux: the shared
# steps tools/ui-scripts/annotation-selection.mitcad-ui on the design that
# mitcad-cli makes (annotation-selection.json) in the Floating layout, then
# in the Docked one on the design saved there; each saved design checked
# with annotation-selection-check.json.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-annotation-selection-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-annotation-selection'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'annotation-selection.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/annotation-selection.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/annotation-selection.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Ui-StartApp "annotation-selection-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(140000)) { Ui-Fail "${layout}: driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${layout}: selected, outlined, deleted and dragged"
  Ui-StopApp
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/annotation-selection-check.json') --open $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${layout}: the saved design does not pass annotation-selection-check.json" }
}
Write-Host 'PASS: annotations selected, deleted and dragged in the view, in both layouts'
