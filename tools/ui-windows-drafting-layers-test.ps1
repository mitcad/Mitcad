# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/drafting/src/layers.rs core/drafting/src/properties.rs
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing tools/ui-scripts/drafting-layers.mitcad-ui tools/ui-scripts/drafting-layers.json
# check-all sources: app/MainWindow.cpp app/framework/MessageLog.cpp app/browser/DocumentHost.hpp
# The 2D drafting layers and the Properties palette (mitcad#4743) in the
# build VM: the steps tools/ui-scripts/drafting-layers.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-layers.json:
# Drawing1 with two model space viewports and a line on the sheet): the
# sheet panel's New Layer adds Layer1, view 1's VP Freeze freezes it in
# that viewport only, and the Properties palette moves the sheet's line to
# Layer1 and gives it the DASHED line type.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-layers-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-layers'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-layers.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-layers.mitcad-ui'
Ui-StartApp 'drafting-layers' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting layers driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting layers driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"cmd":"drafting_add_layer"' 'New Layer added a layer'
Ui-ExpectLog 'TestDriver: model text layers.name=Layer1.viewport_frozen = true' 'VP Freeze froze Layer1 in view 1'
Ui-ExpectLog 'TestDriver: model text layers.name=Layer1.viewport_frozen = false' 'Layer1 stayed thawed in view 2'
Ui-ExpectLog '"linetype":"DASHED"' 'the Properties palette changed the line type'
Ui-ExpectLog 'TestDriver: done' 'a layer made, frozen in one viewport, a selection moved to it and dashed'
Ui-StopApp
Write-Host 'PASS: drafting layers'
