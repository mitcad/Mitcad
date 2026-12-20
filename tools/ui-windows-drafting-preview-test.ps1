# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SnapMarkers.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_preview.rs core/model-api/src/drafting_snap.rs core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/render.rs core/drafting/src/snap
# check-all sources: tools/ui-scripts/drafting-preview.mitcad-ui tools/ui-scripts/drafting-preview.json
# Live previews of the 2D drafting commands (mitcad#5542) in the build VM:
# the steps tools/ui-scripts/drafting-preview.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-preview.json: Drawing1 with
# two lines in its model space): the pointer moved during Line, Circle, Move
# and a Linear dimension on the Model tab, each preview read from the log
# the drawing area writes.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-preview-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-preview'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-preview.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-preview.mitcad-ui'
Ui-StartApp 'drafting-preview' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting preview driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting preview driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting preview: line at 40,10 from 10,40: 1 added, 0 changed, 0 removed' 'Line previewed its segment with the band'
Ui-ExpectLog 'Drafting preview: circle at 40,10 from 25,10: 1 added, 0 changed, 0 removed' 'Circle previewed the circle through the pointer'
Ui-ExpectLog 'Drafting preview: move at 40,40 from 10,10: 0 added, 1 changed, 0 removed' 'Move previewed the line where it goes'
Ui-ExpectLog 'Drafting preview: dim_linear at 10,10: 1 added, 0 changed, 0 removed' 'the Linear dimension previewed through the pointer'
Ui-ExpectLog ' from 20,20: 1 added, 0 changed, 0 removed' 'the first Rectangle in a new drawing previewed'
Ui-ExpectLog 'TestDriver: done' 'every preview followed the pointer and nothing of them stayed'
Ui-StopApp
Write-Host 'PASS: drafting preview'
