# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/select_cmds.rs core/drafting/src/command/line.rs
# check-all sources: tools/ui-scripts/drafting-quick-select.mitcad-ui tools/ui-scripts/drafting-quick-select.json
# 2D drafting Quick Select and Select Similar (mitcad#5216) in the build
# VM: the steps tools/ui-scripts/drafting-quick-select.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-quick-select.json):
# Quick Select of the circles on one layer, Select Similar from one block
# reference, Erase taking them each time.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-quick-select-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-quick-select'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # files left by an earlier run
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-quick-select.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-quick-select.mitcad-ui'
Ui-StartApp 'drafting-quick-select' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting quick select driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting quick select driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing opened: D1 Drawing1' 'the drawing opened'
Ui-ExpectLog 'Quick Select found 2 entities' 'the circles on one layer selected'
Ui-ExpectLog 'Select Similar found 2 entities' 'the references of one block selected'
Ui-ExpectLog 'Erase in the model space of Drawing1' 'what was found erased'
Ui-ExpectLog 'TestDriver: done' 'the other circle and block reference kept'
Ui-StopApp
Write-Host 'PASS: drafting Quick Select and Select Similar'
