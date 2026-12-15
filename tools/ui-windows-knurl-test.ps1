# SPDX-License-Identifier: MIT
# check-all sources: app/commands/KnurlCommands.cpp core/model/src/features/knurl.rs geometry/src/knurl.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/knurl.mitcad-ui tools/ui-scripts/knurl.json
# Knurl (mitcad#4614) in the build VM, as tools/ui-knurl-test.sh on Linux: the
# shared steps tools/ui-scripts/knurl.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/knurl.json). A shaft's side knurled, the teeth said, then edited from the timeline.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-knurl-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-knurl'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'knurl.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/knurl.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/knurl.mitcad-ui'
Ui-StartApp 'knurl' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'knurl driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "knurl driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added knurl \(Crossed, Raised Points \(RGE\)\)' 'the knurl was added'
Ui-ExpectLog 'TestDriver: done' 'Knurl (mitcad#4614): every step of the script'
Ui-StopApp
Write-Host 'PASS: Knurl (mitcad#4614)'
