# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/variables.rs core/drafting/src/matching.rs
# check-all sources: tools/ui-scripts/drafting-command-history.mitcad-ui tools/ui-scripts/drafting-command-history.json
# The drafting command line's input history, U typed, a variable typed and
# Match Properties (mitcad#5228) in the build VM: the steps
# tools/ui-scripts/drafting-command-history.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-command-history.json):
# LTSCALE typed and changed, a circle drawn, Up recalling C, U undoing the
# circle through the window's Undo, MA copying a line's layer onto another;
# the command history shown by its button and by F2 and copied
# (mitcad#5239).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-command-history-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-command-history'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-command-history.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-command-history.mitcad-ui'
Ui-StartApp 'drafting-command-history' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting command history driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting command history driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"undo":"Variable in the paper space of Sheet1 of Drawing1"' 'LTSCALE typed was one undo step'
Ui-ExpectLog 'Drafting input recalled: c' 'Up recalled C'
Ui-ExpectLog 'Undo: Circle in the paper space of Sheet1 of Drawing1' 'U undid the circle through the window''s Undo'
Ui-ExpectLog 'TestDriver: model text entity.layer = 8' 'MA copied the layer (Walls, by its handle)'
Ui-ExpectLog 'Drafting command history opened by button: ' 'the button opened the command history'
Ui-ExpectLog 'Drafting command history closed by F2' 'F2 closed the command history'
Ui-ExpectLog 'TestDriver: done' 'the command line took the variable, the circle, Up, U and MA, and showed its history'
Ui-StopApp
Write-Host 'PASS: drafting command history'
