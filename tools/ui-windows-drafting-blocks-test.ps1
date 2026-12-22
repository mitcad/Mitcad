# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_blocks.rs core/model-api/src/drafting_line.rs core/model-api/src/drafting_view.rs core/drafting/src/blocks core/drafting/src/blocks.rs core/drafting/src/command core/drafting/src/render.rs
# check-all sources: tools/ui-scripts/drafting-blocks.mitcad-ui tools/ui-scripts/drafting-blocks.json
# check-all sources: tools/ui-scripts/drafting-blocks-library.json core/drafting/src/xref.rs core/model/src/file/mod.rs
# 2D drafting blocks in a drawing's model space (mitcad#4747) in the build
# VM: the steps tools/ui-scripts/drafting-blocks.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drafting-blocks.json: Drawing1
# with a line in its model space): an attribute definition, a block of it
# and the line picked by a window, a reference inserted with a value and
# drawn through the view's tiles, the value edited, and the block edited
# in place through the reference and saved; all typed at the command line.
# Since mitcad#5810 Insert Block's chooser and its From File... on a second
# design (tools/ui-scripts/drafting-blocks-library.json, library.mitcad).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-blocks-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-blocks'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-blocks.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-blocks-library.json') --save (Join-Path $work 'library.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-blocks.mitcad-ui'
Ui-StartApp 'drafting-blocks' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting blocks driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting blocks driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"undo":"Block in the model space of Drawing1"' 'the block was defined'
Ui-ExpectLog '"undo":"Insert in the model space of Drawing1"' 'the block was inserted'
Ui-ExpectLog '"undo":"Edit Attributes in the model space of Drawing1"' 'the reference''s value was edited'
Ui-ExpectLog '"undo":"Close Block in the model space of Drawing1"' 'the block edited in place was saved'
Ui-ExpectLog 'Insert Block chosen: Door from the drawing' 'the chooser gave the drawing''s block'
Ui-ExpectLog 'Insert Block chosen: A from library[.]mitcad' 'the chooser gave the design''s block'
Ui-ExpectLog 'TestDriver: done' 'the drawing took the blocks'
Ui-StopApp
Write-Host 'PASS: drafting blocks'
