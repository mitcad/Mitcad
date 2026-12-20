# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/hatch core/drafting/src/command core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-hatch.mitcad-ui tools/ui-scripts/drafting-hatch.json tools/ui-scripts/drafting-hatch.pat
# 2D drafting hatch by a picked point (mitcad#4746) in the build VM: the
# steps tools/ui-scripts/drafting-hatch.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-hatch.json: Drawing1 with one
# A3 sheet, a rectangle with a circle in its paper space): Hatch typed by
# its alias, a click outside refused, a click between the rectangle and
# the circle hatching the rectangle with the circle as its island, as one
# undo step; then the circle hatched with a pattern of the user's own
# pattern file (tools/ui-scripts/drafting-hatch.pat, mitcad#5015).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-hatch-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-hatch'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-hatch.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
# The user's own pattern file (mitcad#5015).
$env:MITCAD_DRAFTING_PATTERNS = Join-Path $PSScriptRoot 'ui-scripts/drafting-hatch.pat'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-hatch.mitcad-ui'
Ui-StartApp 'drafting-hatch' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting hatch driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting hatch driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"command":"hatch"' 'Hatch started by its alias'
Ui-ExpectLog '"undo":"Hatch in the paper space of Sheet1 of Drawing1"' 'the hatch made as one undo step'
Ui-ExpectLog 'Drafting hatch patterns: TESTGRID' "the user's pattern file read"
Ui-ExpectLog 'TestDriver: done' 'the sheet took the hatch'
Ui-StopApp
Write-Host 'PASS: drafting hatch'
