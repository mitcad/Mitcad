# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriverEnvironment.cpp tools/cli
# check-all sources: tools/ui-scripts/drafting-look-reference.mitcad-ui tools/ui-scripts/drawing-blank-sheet.json
# The 3D side's panels and dialogs as references for the look review of
# 2D drafting (mitcad#5347): the steps tools/ui-scripts/drafting-look-reference.mitcad-ui
# on the design that mitcad-cli makes (tools/ui-scripts/drawing-blank-sheet.json).
# Its pictures come only in a look run (tools/ui-windows-drafting-look-test.ps1);
# no ctest of its own.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-look-reference-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-look-reference'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # files left by an earlier run
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'reference.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-blank-sheet.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-look-reference.mitcad-ui'
Ui-StartApp 'drafting-look-reference' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting look reference driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting look reference driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the reference pictures taken'
Ui-StopApp
Write-Host 'PASS: drafting look reference'
