# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/drafting/src/properties core/drafting/src/properties.rs core/drafting/src/layers.rs
# check-all sources: tools/ui-scripts/drafting-properties-model.mitcad-ui tools/ui-scripts/drafting-properties-model.json tools/ui-scripts/drafting-dynamic-door.dxf
# The Properties of the Model tab's selection (mitcad#5217) in the build
# VM: the steps tools/ui-scripts/drafting-properties-model.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-properties-model.json)
# and the door of tools/ui-scripts/drafting-dynamic-door.dxf: a circle's
# Radius typed, a hatch's Scale typed, a block reference's attribute value
# typed, a mixed selection's Layer chosen, and the door's Visibility State
# chosen in the drawing panel.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-properties-model-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-properties-model'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # files left by an earlier run
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-properties-model.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$door = Join-Path $work 'door.dxf'
Copy-Item (Join-Path $PSScriptRoot 'ui-scripts/drafting-dynamic-door.dxf') $door
# In the model's JSON command: forward slashes.
$env:MITCAD_DRAFTING_DXF = $door.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-properties-model.mitcad-ui'
Ui-StartApp 'drafting-properties-model' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting properties driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting properties driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"radius":"8"' "the circle's radius typed"
Ui-ExpectLog '"pattern_scale":"2"' "the hatch's scale typed"
Ui-ExpectLog '"attribute:NUMBER":"D9"' "the attribute's value typed"
Ui-ExpectLog '"layer":"Walls"' 'the mixed selection moved to Walls'
Ui-ExpectLog '"dynamic:Visibility State":"Closed"' 'the door shown closed'
Ui-ExpectLog 'TestDriver: done' 'every step passed'
Ui-StopApp
Write-Host 'PASS: drafting properties of the model space'
