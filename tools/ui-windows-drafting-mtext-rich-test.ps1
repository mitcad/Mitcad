# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_mtext.rs core/model-api/src/drafting_layers.rs core/drafting/src/text core/drafting/src/command
# check-all sources: core/drafting/src/render core/drafting/src/properties.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-mtext-rich.mitcad-ui tools/ui-scripts/drafting-mtext-rich.json
# Rich multiline texts of 2D drafting (mitcad#5222) in the build VM: the
# steps tools/ui-scripts/drafting-mtext-rich.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-mtext-rich.json: Drawing1 with
# one A3 sheet): Multiline Text in two columns takes a numbered list and a
# stacked fraction in the in-place editor, a double-click edits it shown
# formatted, and a masked text hides the line under it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-mtext-rich-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-mtext-rich'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-mtext-rich.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-mtext-rich.mitcad-ui'
Ui-StartApp 'drafting-mtext-rich' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting rich text driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting rich text driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting text editor gave 4 lines' 'the editor gave the list, the stack and the last line'
Ui-ExpectLog 'Drafting text double-clicked: MTEXT' 'a double-click started Edit Text'
Ui-ExpectLog 'TestDriver: done' 'a text in columns typed and edited formatted, a masked text over a line'
Ui-StopApp
Write-Host 'PASS: drafting rich text'
