# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_clip.rs core/drafting/src/command core/drafting/src/clipboard.rs core/drafting/src/inquiry.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-clipboard.mitcad-ui tools/ui-scripts/drafting-clipboard.json
# Measure and the clipboard of 2D drafting (mitcad#4750) in the build VM:
# the steps tools/ui-scripts/drafting-clipboard.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-clipboard.json: Drawing1 with
# a line on its sheet, Drawing2 with an empty sheet): Distance between the
# line's ends shows its report over the command line; CopyBase copies the
# line picked on the sheet; PasteClip in Drawing2 pastes it at a typed
# point, one undo step.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-clipboard-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-clipboard'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-clipboard.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-clipboard.mitcad-ui'
Ui-StartApp 'drafting-clipboard' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting clipboard driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting clipboard driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Panel Drafting result values: Distance = 100.0000' 'Distance''s report shown over the command line'
Ui-ExpectLog 'Drafting clip copied: 1 entities' 'CopyBase copied the line picked on the sheet'
Ui-ExpectLog '"undo":"PasteClip in the paper space of Sheet1 of Drawing2"' 'PasteClip pasted into Drawing2 as one undo step'
Ui-ExpectLog 'TestDriver: model text entity.end = [150,50]' 'the line pasted at the typed point'
Ui-ExpectLog 'TestDriver: done' 'measured, copied from one drawing and pasted into another'
Ui-StopApp
Write-Host 'PASS: drafting clipboard'
