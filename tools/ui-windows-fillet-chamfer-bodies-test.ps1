# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/framework/CommandSession.cpp core/model-api/src/lib.rs app/framework/TestDriver.cpp tools/cli
# Fillet and Chamfer on the edges of two bodies in one command (mitcad#3829,
# GitHub mitcad/Mitcad#1338) in the build VM, as
# tools/ui-fillet-chamfer-bodies-test.sh on Linux: the shared steps
# tools/ui-scripts/fillet-chamfer-bodies.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/fillet-chamfer-bodies.json), two blocks
# apart. One OK adds a chamfer or a fillet to each body as one undo step,
# a failure on the second body names it, Cancel adds nothing, an edit takes
# its own body only, and save and reopen keep each feature.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-fillet-chamfer-bodies-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-fillet-chamfer-bodies'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'fillet-chamfer-bodies.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/fillet-chamfer-bodies.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/fillet-chamfer-bodies.mitcad-ui'
Ui-StartApp 'fillet-chamfer-bodies' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'Fillet and Chamfer on two bodies driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Fillet and Chamfer on two bodies driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Preview Chamfer: failed: Body2: ' 'a chamfer too big for the second body names it'
Ui-ExpectLog 'Chamfer: 2 features added as one undo step' 'OK adds a chamfer to each body'
Ui-ExpectLog 'Fillet: 2 features added as one undo step' 'OK adds a fillet to each body of the selection'
Ui-ExpectLog 'Preview Chamfer: not built: An edit changes the feature of one body' 'an edit takes the edges of its own body only'
Ui-ExpectLog 'TestDriver: done' 'each body gets its own feature, undone and reopened as one'
Ui-StopApp
Write-Host 'PASS: Fillet and Chamfer add a feature to each body of the picks'
