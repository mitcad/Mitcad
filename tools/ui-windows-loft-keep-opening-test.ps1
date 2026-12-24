# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp geometry/src/loft.cpp geometry/src/loft_skin.cpp core/model/src/features/loft.rs tools/cli
# The Loft panel's Keep Opening (mitcad#5928) in the build VM, as
# tools/ui-loft-keep-opening-test.sh on Linux: the shared steps
# tools/ui-scripts/loft-keep-opening.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/loft-keep-opening.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-loft-keep-opening-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-loft-keep-opening'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'loft-keep-opening.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/loft-keep-opening.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/loft-keep-opening.mitcad-ui'
Ui-StartApp 'loft-keep-opening' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'loft keep opening driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "loft keep opening driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Edited F6' 'the loft between the two faces is edited with Keep Opening'
Ui-ExpectLog 'TestDriver: done' 'hollow with Keep Opening, kept when opened again, filled again when cleared'
Ui-StopApp
Write-Host 'PASS: the Loft panel offers Keep Opening for two faces, keeps it through edits and fills the loft again when it is cleared'
