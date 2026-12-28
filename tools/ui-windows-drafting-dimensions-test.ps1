# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/model-drawing/src/annotate_drafting.rs core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-dimensions.mitcad-ui tools/ui-scripts/drafting-dimensions.json
# 2D drafting dimensions (mitcad#4745) in the build VM: the steps
# tools/ui-scripts/drafting-dimensions.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-dimensions.json: Drawing1
# with one A3 sheet, a line in its paper space): Linear typed by its
# alias, clicks on the line's ends and above them making a dimension of
# 100, and Aligned on the line clicked away from its ends, each as one
# undo step.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-dimensions-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-dimensions'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-dimensions.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-dimensions.mitcad-ui'
Ui-StartApp 'drafting-dimensions' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting dimensions driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting dimensions driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"command":"dim_linear"' 'Linear started by its alias'
Ui-ExpectLog '"undo":"Linear in the paper space of Sheet1 of Drawing1"' 'the dimension made as one undo step'
Ui-ExpectLog 'TestDriver: done' 'the sheet took the dimension'
Ui-StopApp
Write-Host 'PASS: drafting dimensions'
