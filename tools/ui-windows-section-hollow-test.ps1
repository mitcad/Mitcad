# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSection.cpp core/cpp/bridge/analysis.cpp geometry/analysis/src/section.cpp tools/cli
# Hollow bodies cut by Section Analysis at the origin's YZ plane with Flip
# both ways (mitcad#6830) in the build VM, as tools/ui-section-hollow-test.sh
# on Linux: the shared steps tools/ui-scripts/section-hollow.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/section-hollow.json): a
# closed hollow box and an open cup, both placed by a Move.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-section-hollow-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-section-hollow'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'hollow.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/section-hollow.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/section-hollow.mitcad-ui'
Ui-StartApp 'section-hollow' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail 'section hollow driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "section hollow driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'hollow bodies halved at the YZ plane, Flip both ways'
Ui-StopApp
Write-Host 'PASS: hollow bodies halved at the YZ plane, Flip both ways'
