# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamNest.cpp app/cam/MainWindowCamNestView.cpp app/MainWindowJoints.cpp app/MainWindowMotion.cpp app/MainWindowExplode.cpp app/cam/NestPartsDialog.cpp app/OcctViewer.cpp core/model-cam/src/document/cam/nest.rs core/model-api/src/cut_sheets/nest.rs core/model-drawing/src/nesting.rs app/framework/TestDriver.cpp tools/cli tools/ui-scripts/nest-parts.mitcad-ui tools/ui-scripts/nest-parts.json
# Nest Parts (mitcad#3698) in the build VM, as tools/ui-nest-parts-test.sh on Linux: the
# shared steps tools/ui-scripts/nest-parts.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/nest-parts.json). The Nest Parts dialog lays two
# boards out on a stock sheet with a setup for it; the copies are drawn in the view, and
# a face clicked on a copy selects its board's own face.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-nest-parts-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-nest-parts'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'nest-parts.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/nest-parts.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/nest-parts.mitcad-ui'
Ui-StartApp 'nest-parts' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'nest-parts driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "nest-parts driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Nest Parts: 3 of 3 copies on 1 sheet(s), 0 issue(s)' 'the parts were nested'
Ui-ExpectLog 'Nest copies shown: Nest 1 S01 3' 'the copies were drawn'
Ui-ExpectLog 'TestDriver: done' 'Nest Parts (mitcad#3698): every step of the script'
Ui-StopApp
Write-Host 'PASS: Nest Parts (mitcad#3698)'
