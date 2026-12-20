# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_view.rs core/model-api/src/drafting_line.rs core/drafting/src/ucs.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-ucs.mitcad-ui tools/ui-scripts/drafting-ucs.json
# User coordinate systems on the Model tab (mitcad#4902) in the build VM:
# the steps tools/ui-scripts/drafting-ucs.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-ucs.json: Drawing1 with a
# line in its model space): the world's UCS icon, UCS by two points typed
# and the icon turned, Line's points typed in the UCS and with * in the
# world's, UCS with Enter back to the world's, and the grid drawn in the
# UCS turned 30 degrees (mitcad#5015).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-ucs-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-ucs'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-ucs.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-ucs.mitcad-ui'
Ui-StartApp 'drafting-ucs' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting UCS driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting UCS driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting UCS icon: ' 'the Model tab painted the UCS icon'
Ui-ExpectLog 'UCS 50,20 at 90 degrees' 'UCS by two points turned the icon'
Ui-ExpectLog 'Drafting grid: every 10 at 90 degrees' 'the grid turned with the UCS'
Ui-ExpectLog 'Drafting grid: every 10 at 0 degrees' 'the Model tab drew the grid on the world''s axes'
Ui-ExpectLog '"undo":"Line in the model space of Drawing1"' 'Line drew with points typed in the UCS'
Ui-ExpectLog 'TestDriver: done' 'the Model tab took the UCS'
Ui-StopApp
Write-Host 'PASS: drafting UCS'
