# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/geom2d/src
# check-all sources: tools/ui-scripts/drafting-modify-geometry.mitcad-ui tools/ui-scripts/drafting-modify-geometry.json
# 2D drafting modify commands on a drawing's sheet (mitcad#4742) in the
# build VM: the steps tools/ui-scripts/drafting-modify-geometry.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-modify-geometry.json:
# Drawing1 with one A3 sheet and two crossing lines in its paper space):
# Offset, Trim and Fillet, each object picked by a click on it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-modify-geometry-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-modify-geometry'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-modify-geometry.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-modify-geometry.mitcad-ui'
Ui-StartApp 'drafting-modify-geometry' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting modify driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting modify driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'undo":"Offset in the paper space of Sheet1 of Drawing1' 'Offset copied the clicked line'
Ui-ExpectLog 'undo":"Trim in the paper space of Sheet1 of Drawing1' 'Trim cut the clicked end'
Ui-ExpectLog 'undo":"Fillet in the paper space of Sheet1 of Drawing1' 'Fillet rounded the clicked corner'
Ui-ExpectLog 'TestDriver: done' 'the sheet took the picked objects'
Ui-StopApp
Write-Host 'PASS: drafting modify'
