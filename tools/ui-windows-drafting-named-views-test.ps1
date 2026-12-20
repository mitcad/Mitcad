# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_views.rs core/model-api/src/drafting_line.rs core/drafting/src/named_views.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-named-views.mitcad-ui tools/ui-scripts/drafting-named-views.json
# Named views of 2D drafting (mitcad#5226) in the build VM: the steps
# tools/ui-scripts/drafting-named-views.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-named-views.json: Drawing1
# with lines in its model space and its sheet's view Title): the Model tab
# opening on the extents, a window saved by View's Window, zoomed away and
# restored by View's Restore and from the sheet panel's Named views list,
# the sheet's view restored from the Model tab, and View's Save of the
# window shown.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-named-views-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-named-views'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-named-views.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-named-views.mitcad-ui'
Ui-StartApp 'drafting-named-views' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting named views driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting named views driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting view opened on the extents' 'the Model tab opened on the extents'
Ui-ExpectLog ' Detail | Sheet1 ' 'the panel listed the views by space'
Ui-ExpectLog '"view":{"change":"restore"' 'View''s Restore restored the view'
Ui-ExpectLog 'Drafting named view restored: Detail on the model space' 'the view was shown on the Model tab'
Ui-ExpectLog 'Drafting named view restored: Title on sheet 1' 'the sheet''s view was shown on its sheet'
Ui-ExpectLog 'TestDriver: done' 'named views were saved and restored'
Ui-StopApp
Write-Host 'PASS: drafting named views'
