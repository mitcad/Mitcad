# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamPattern.cpp app/cam/CamPatterns.cpp app/cam/CamPatterns.hpp
# check-all sources: core/cam/src/pattern.rs core/model/src/cam core/model-cam/src/document/cam/patterns.rs tools/cli
# check-all sources: tools/ui-scripts/cam-pattern-axis.mitcad-ui tools/ui-scripts/cam-pattern-axis.json
# Toolpath patterns by picks in the view (mitcad#7227) on Windows, the shared
# input script tools/ui-scripts/cam-pattern-axis.mitcad-ui as
# tools/ui-cam-pattern-axis-test.sh runs it on Linux: a row along a picked
# edge, its quantity a parameter, then the same operations round a pin's
# axis.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cam-pattern-axis'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'cam-pattern-axis.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cam-pattern-axis.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design of the toolpath patterns was not made' }
$env:MITCAD_CAM_LIBRARY_DIR = Join-Path $work 'cam-library'
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cam-pattern-axis.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'cam-pattern-axis' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the toolpath patterns driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the toolpath patterns driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a row along a picked edge and copies turned about a picked axis'
Ui-StopApp
Write-Host 'PASS: toolpath patterns along a picked edge and round a picked axis'
