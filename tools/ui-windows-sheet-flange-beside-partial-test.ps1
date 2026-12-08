# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp core/model/src/sheet/pick.rs core/model/src/sheet/folded/mod.rs app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# A Flange on each free stretch of an edge beside a partial flange
# (mitcad#3752) in the build VM, as
# tools/ui-sheet-flange-beside-partial-test.sh on Linux: the shared steps
# tools/ui-scripts/sheet-flange-beside-partial.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sheet-flange-beside-partial.json, a
# sheet whose Contour Flange covers the middle of an edge). Each stretch
# picked in the view builds there; an edit keeps its stretch until the
# edge is picked again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sheet-flange-beside-partial-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sheet-flange-beside-partial'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sheet-flange-beside-partial.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sheet-flange-beside-partial.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sheet-flange-beside-partial.mitcad-ui'
Ui-StartApp 'sheet-flange-beside-partial' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sheet flange beside a partial flange driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sheet flange beside a partial flange driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added Flange as F6' 'the Flange on the stretch on one side was added'
Ui-ExpectLog 'Edited F6' 'the Flange was edited'
Ui-ExpectLog 'Added Flange as F7' 'a second Flange was added on the stretch freed again'
Ui-ExpectLog 'TestDriver: done' 'each stretch beside the contour flange picked in the view, kept on edit until picked again'
Ui-StopApp
Write-Host 'PASS: a Flange on each stretch beside a partial flange, kept on edit until picked again'
