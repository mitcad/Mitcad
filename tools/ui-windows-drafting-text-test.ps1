# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_text.rs core/drafting/src/text core/drafting/src/command core/drafting/src/render
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing tools/ui-scripts/drafting-text.mitcad-ui tools/ui-scripts/drafting-text.json
# Texts, multileaders and text styles of 2D drafting (mitcad#4744) in the
# build VM: the steps tools/ui-scripts/drafting-text.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drafting-text.json: Drawing1 with
# one A3 sheet): Text writes a line, Text Style makes Notes current with a
# fixed height, Multiline Text and Multileader take their text in the
# in-place editor, and a double-click on the multiline text edits it there.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-text-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-text'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-text.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-text.mitcad-ui'
Ui-StartApp 'drafting-text' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting text driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting text driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting text editor gave 2 lines' 'the editor gave two lines'
Ui-ExpectLog 'Drafting text double-clicked: MTEXT' 'a double-click started Edit Text'
Ui-ExpectLog 'TestDriver: done' 'a text written, a style made current, texts given in place and edited'
Ui-StopApp
Write-Host 'PASS: drafting text'
