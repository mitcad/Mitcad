# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Dialogs.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/drafting/src/command core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-wblock.mitcad-ui tools/ui-scripts/drafting-wblock.json
# Write Block of 2D drafting (mitcad#5223) in the build VM: the steps
# tools/ui-scripts/drafting-wblock.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-wblock.json): the Drawing tab's Write
# Block... runs the command line's steps, a line written as objects with
# Convert to block, the file chosen in the save dialog, and the file
# inserted into another drawing.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-wblock-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-wblock'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # a file left by an earlier run asks to be replaced
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-wblock.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# In the model's JSON command and the file dialog: forward slashes.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-wblock.mitcad-ui'
Ui-StartApp 'drafting-wblock' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting Write Block driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting Write Block driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Write Block started from the Drawing tab: D1' "the Drawing tab's entry started the command"
Ui-ExpectLog 'Drafting input goes on: the model is idle' 'an answer given while a job holds the model waits for it (mitcad#6114)'
Ui-ExpectLog 'Wrote piece.dxf, and the objects are now the block piece' 'the objects were written and converted to a block'
Ui-ExpectLog 'TestDriver model command: drafting_bind_xref' 'the written file was inserted into another drawing'
Ui-ExpectLog 'TestDriver: done' 'the inserted block holds the objects'
Ui-StopApp
Write-Host 'PASS: drafting Write Block'
